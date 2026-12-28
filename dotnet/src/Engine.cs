using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Text;
using PdfTemplateEngine.Wasm;

namespace PdfTemplateEngine;

/// <summary>
/// One running copy of the engine, with at most one template open. <c>engine/src/abi.rs</c> describes how data goes in and
/// out. It can only do one thing at a time.
/// </summary>
internal sealed class Engine : IDisposable
{
    // It needs nothing from outside.
    private readonly EngineModule module = new((_, name) => throw new NotSupportedException(name));

    /// <summary>The template that is open.</summary>
    public byte[]? File { get; private set; }

    /// <summary>Whether it has used so much memory that it isn't worth keeping. It never gives any back.</summary>
    public bool IsLarge => module.memory.Size > 100_000_000;

    public void Open(byte[] file)
    {
        if (File == file) return;
        File = null;
        Call(() => module.open_file(Put(file), file.Length));
        File = file;
    }

    public byte[] Info() => Call(module.info);

    public byte[] Review() => Call(module.review);

    public byte[] CheckData(byte[] data) => Call(() => module.check_data(Put(data), data.Length));

    public byte[] Render(byte[] data, byte[] options) =>
        Call(() => module.render(Put(data), data.Length, Put(options), options.Length));

    public void Dispose() => module.Dispose();

    /// <summary>
    /// Calls the engine. After a <see cref="PdfTemplateException"/>, it can be used again. After any other exception, it
    /// can't.
    /// </summary>
    internal byte[] Call(Func<int> run)
    {
        try
        {
            var reply = run();
            var hasFailed = Marshal.ReadInt32(At(reply) + 4) != 0;
            var content = Read(reply);
            module.engine_free(reply, content.Length + 8);
            return hasFailed ? throw new PdfTemplateException(Json.Read(content)) : content;
        }
        catch (Exception e) when (e is not PdfTemplateException)
        {
            throw new InvalidOperationException($"The PDF engine failed. {Reason()}".TrimEnd(), e);
        }
    }

    private int Put(byte[] bytes)
    {
        var pointer = module.engine_alloc(bytes.Length);
        Marshal.Copy(bytes, 0, At(pointer), bytes.Length);
        return pointer;
    }

    private byte[] Read(int reply)
    {
        var content = new byte[Marshal.ReadInt32(At(reply))];
        Marshal.Copy(At(reply) + 8, content, 0, content.Length);
        return content;
    }

    // Pointers have no sign, but the numbers of WebAssembly do.
    private IntPtr At(int pointer) => module.memory.Start + (nint)(uint)pointer;

    private string Reason()
    {
        var reply = module.engine_failure();
        return reply == 0 ? "" : Encoding.UTF8.GetString(Read(reply));
    }
}

/// <summary>
/// The engines for all templates. As many can work at once as the computer has processors, and others wait. So a server with
/// hundreds of threads and templates doesn't need hundreds of engines.
/// </summary>
internal static class EnginePool
{
    /// <summary>
    /// Images with deeply nested parts need about 1.5 MB. .NET can't recover when a stack is too small: it ends the program.
    /// </summary>
    private const int StackSize = 16 * 1024 * 1024;

    private static readonly SemaphoreSlim Free = new(Environment.ProcessorCount);

    /// <summary>
    /// What nobody uses at the moment. There is one place for each processor, which is empty until somebody needs it.
    /// </summary>
    internal static readonly List<Engine?> Idle = [.. new Engine?[Environment.ProcessorCount]];

    /// <summary>Runs something in an engine that has this template open.</summary>
    public static T Use<T>(byte[] file, Func<Engine, T> run)
    {
        T result = default!;
        ExceptionDispatchInfo? failure = null;
        var thread = new Thread(() =>
        {
            try
            {
                result = Run(file, run);
            }
            catch (Exception e)
            {
                failure = ExceptionDispatchInfo.Capture(e);
            }
            finally
            {
                // Not after Join: somebody can interrupt the thread that waits there.
                Free.Release();
            }
        }, StackSize)
        { IsBackground = true, Name = "PDF engine" };

        Free.Wait();
        try
        {
            thread.UnsafeStart();
        }
        catch
        {
            Free.Release();
            throw;
        }
        thread.Join();
        failure?.Throw();
        return result;
    }

    private static T Run<T>(byte[] file, Func<Engine, T> run)
    {
        var engine = Take(file);
        var isUsable = false;
        try
        {
            engine ??= new();
            engine.Open(file);
            var result = run(engine);
            isUsable = !engine.IsLarge;
            return result;
        }
        catch (PdfTemplateException)
        {
            isUsable = true;
            throw;
        }
        finally
        {
            if (!isUsable) engine?.Dispose();
            GiveBack(isUsable ? engine : null);
        }
    }

    private static Engine? Take(byte[] file)
    {
        lock (Idle)
        {
            // Otherwise, take the first place. It is empty, or its engine has had nothing to do for the longest time.
            var i = Math.Max(0, Idle.FindLastIndex(engine => engine?.File == file));
            var engine = Idle[i];
            Idle.RemoveAt(i);
            return engine;
        }
    }

    private static void GiveBack(Engine? engine)
    {
        lock (Idle) Idle.Insert(engine is null ? 0 : Idle.Count, engine);
    }
}
