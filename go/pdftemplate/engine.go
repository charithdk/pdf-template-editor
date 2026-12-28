package pdftemplate

import (
	"context"
	_ "embed"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"runtime/debug"
	"slices"
	"sync"

	"github.com/tetratelabs/wazero"
	"github.com/tetratelabs/wazero/api"
)

//go:embed engine.wasm
var wasm []byte

// A pool has the engines for all templates. As many can work at once as the computer has processors, and others wait. So a
// server with hundreds of goroutines and templates doesn't need hundreds of engines.
type pool struct {
	free chan struct{}
	lock sync.Mutex
	// What nobody uses at the moment. There is one place for each processor, which is nil until somebody needs it.
	idle []*engine
}

var engines = newPool(runtime.GOMAXPROCS(0))

func newPool(size int) *pool {
	return &pool{free: make(chan struct{}, size), idle: make([]*engine, size)}
}

// read calls the engine and reads its reply.
func (p *pool) read(reply any, template *Template, name string, arguments ...[]byte) error {
	content, err := p.call(template, name, arguments...)
	if err != nil {
		return err
	}
	return json.Unmarshal(content, reply)
}

// call runs a function of an engine that has this template open.
func (p *pool) call(template *Template, name string, arguments ...[]byte) ([]byte, error) {
	p.free <- struct{}{}
	e := p.take(template)
	isUsable := false
	defer func() {
		if e != nil && (!isUsable || e.isLarge()) {
			e.module.Close(context.Background())
			e = nil
		}
		p.giveBack(e)
		<-p.free
	}()
	if e == nil {
		var err error
		if e, err = newEngine(); err != nil {
			return nil, err
		}
	}
	content, err := e.callWith(template, name, arguments...)
	// After any other error, the engine can't be used again.
	var mistake *Error
	isUsable = err == nil || errors.As(err, &mistake)
	return content, err
}

func (p *pool) take(template *Template) *engine {
	p.lock.Lock()
	defer p.lock.Unlock()
	// If no engine has it open, take the first place. It's empty, or its engine has had nothing to do for the longest time.
	i := len(p.idle) - 1
	for i > 0 && (p.idle[i] == nil || p.idle[i].template != template) {
		i--
	}
	e := p.idle[i]
	p.idle = slices.Delete(p.idle, i, i+1)
	return e
}

func (p *pool) giveBack(e *engine) {
	p.lock.Lock()
	defer p.lock.Unlock()
	if e == nil {
		p.idle = slices.Insert(p.idle, 0, nil)
	} else {
		p.idle = append(p.idle, e)
	}
}

// An engine is one running copy of engine.wasm, with at most one template open. engine/src/abi.rs describes how data goes in
// and out. It can only do one thing at a time.
type engine struct {
	module   api.Module
	template *Template
}

// compile turns the engine into code for this computer.
var compile = sync.OnceValues(func() (func() (api.Module, error), error) {
	instantiate := func(config wazero.RuntimeConfig) (func() (api.Module, error), error) {
		ctx := context.Background()
		r := wazero.NewRuntimeWithConfig(ctx, config)
		module, err := r.CompileModule(ctx, wasm)
		if err != nil {
			r.Close(ctx)
			return nil, err
		}
		return func() (api.Module, error) {
			// Only modules without a name can be there several times.
			return r.InstantiateModule(ctx, module, wazero.NewModuleConfig().WithName(""))
		}, nil
	}
	// This takes one to two seconds, so the result is kept.
	if cache, err := openCache(); err == nil {
		if result, err := instantiate(wazero.NewRuntimeConfig().WithCompilationCache(cache)); err == nil {
			return result, nil
		}
		// Perhaps the disk is full.
	}
	return instantiate(wazero.NewRuntimeConfig())
})

// openCache uses the folder that the system has for such things.
func openCache() (wazero.CompilationCache, error) {
	isWazero := func(module *debug.Module) bool { return module.Path == "github.com/tetratelabs/wazero" }
	if info, ok := debug.ReadBuildInfo(); !ok || !slices.ContainsFunc(info.Deps, isWazero) {
		// Then wazero doesn't know its own version either, and might read what another version wrote.
		return nil, errors.New("nobody knows the version of wazero")
	}
	folder, err := os.UserCacheDir()
	if err != nil {
		return nil, err
	}
	return wazero.NewCompilationCacheWithDir(filepath.Join(folder, "pdftemplate"))
}

func newEngine() (*engine, error) {
	instantiate, err := compile()
	if err != nil {
		return nil, fmt.Errorf("the PDF engine can't start: %w", err)
	}
	module, err := instantiate()
	if err != nil {
		return nil, fmt.Errorf("the PDF engine can't start: %w", err)
	}
	return &engine{module: module}, nil
}

// isLarge says whether it has used so much memory that it isn't worth keeping. It never gives any back.
func (e *engine) isLarge() bool {
	return e.module.Memory().Size() > 100_000_000
}

func (e *engine) callWith(template *Template, name string, arguments ...[]byte) ([]byte, error) {
	if e.template != template {
		e.template = nil
		if _, err := e.call("open_file", template.file); err != nil {
			return nil, err
		}
		e.template = template
	}
	return e.call(name, arguments...)
}

// call calls the engine. After an [*Error], it can be used again. After any other error, it can't.
func (e *engine) call(name string, arguments ...[]byte) ([]byte, error) {
	content, hasFailed, err := e.try(name, arguments...)
	if err != nil {
		return nil, fmt.Errorf("the PDF engine failed. %s %w", e.reason(), err)
	}
	if hasFailed {
		mistake := &Error{}
		if err := json.Unmarshal(content, mistake); err != nil {
			return nil, err
		}
		return nil, mistake
	}
	return content, nil
}

func (e *engine) try(name string, arguments ...[]byte) (content []byte, hasFailed bool, err error) {
	var numbers []uint64
	for _, argument := range arguments {
		pointer, err := e.run("engine_alloc", uint64(len(argument)))
		if err != nil {
			return nil, false, err
		}
		if !e.module.Memory().Write(pointer, argument) {
			return nil, false, errors.New("there isn't enough memory")
		}
		numbers = append(numbers, uint64(pointer), uint64(len(argument)))
	}
	reply, err := e.run(name, numbers...)
	if err != nil {
		return nil, false, err
	}
	content, hasFailed = e.read(reply)
	_, err = e.run("engine_free", uint64(reply), uint64(len(content)+8))
	return content, hasFailed, err
}

func (e *engine) run(name string, numbers ...uint64) (uint32, error) {
	results, err := e.module.ExportedFunction(name).Call(context.Background(), numbers...)
	if err != nil || len(results) == 0 {
		return 0, err
	}
	return api.DecodeU32(results[0]), nil
}

func (e *engine) read(reply uint32) (content []byte, hasFailed bool) {
	head, _ := e.module.Memory().Read(reply, 8)
	view, _ := e.module.Memory().Read(reply+8, binary.LittleEndian.Uint32(head))
	return slices.Clone(view), binary.LittleEndian.Uint32(head[4:]) != 0
}

func (e *engine) reason() string {
	reply, err := e.run("engine_failure")
	if reply == 0 || err != nil {
		return ""
	}
	reason, _ := e.read(reply)
	return string(reason)
}
