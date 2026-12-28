package io.github.charithdk.pdftemplate;

import io.github.charithdk.pdftemplate.internal.EngineModule;
import java.nio.charset.StandardCharsets;
import java.util.Map;
import run.endive.runtime.ByteArrayMemory;
import run.endive.runtime.Instance;
import run.endive.runtime.Memory;
import run.endive.wasm.WasmEngineException;

/**
 * One running copy of the engine, with at most one template open. {@code engine/src/abi.rs} describes how data goes in
 * and out. It isn't safe to use from several threads at once.
 */
final class Engine {
    private final Instance instance;
    private final Memory memory;
    private byte[] template;

    Engine() {
        instance = Instance.builder(EngineModule.load())
                .withMachineFactory(EngineModule::create)
                .withMemoryFactory(ByteArrayMemory::new)
                .build();
        memory = instance.memory();
    }

    /** The template that is open, or null. */
    byte[] template() {
        return template;
    }

    void open(byte[] file) {
        if (template != file) {
            template = null;
            call("open_file", file);
            template = file;
        }
    }

    /**
     * Calls the engine.
     *
     * @throws PdfTemplateException if there is a mistake in what it was given. The engine can be used again afterwards
     * @throws IllegalStateException if the engine itself failed. It must not be used again
     */
    byte[] call(String name, byte[]... arguments) {
        try {
            long[] numbers = new long[2 * arguments.length];
            for (int i = 0; i < arguments.length; i++) {
                int pointer = (int) run("engine_alloc", arguments[i].length);
                memory.write(pointer, arguments[i]);
                numbers[2 * i] = pointer;
                numbers[2 * i + 1] = arguments[i].length;
            }
            int reply = (int) run(name, numbers);
            byte[] content = read(reply);
            boolean failed = memory.readInt(reply + 4) != 0;
            instance.export("engine_free").apply(reply, content.length + 8);
            if (failed) {
                throw new PdfTemplateException(Json.object(Json.parse(content)));
            }
            return content;
        } catch (WasmEngineException | StackOverflowError e) {
            throw new IllegalStateException("The PDF engine failed. " + reason(), e);
        }
    }

    private long run(String name, long... numbers) {
        return instance.export(name).apply(numbers)[0];
    }

    private byte[] read(int reply) {
        return memory.readBytes(reply + 8, memory.readInt(reply));
    }

    private String reason() {
        int reply = (int) run("engine_failure");
        return reply == 0 ? "" : new String(read(reply), StandardCharsets.UTF_8);
    }
}
