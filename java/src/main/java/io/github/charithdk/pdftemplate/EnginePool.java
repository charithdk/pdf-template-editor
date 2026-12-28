package io.github.charithdk.pdftemplate;

import java.lang.ref.SoftReference;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.Semaphore;

/**
 * The engines for all templates. As many can work at once as the computer has processors, and others wait. So a server
 * with hundreds of threads and templates doesn't need hundreds of engines.
 */
final class EnginePool {
    private static final int SIZE = Runtime.getRuntime().availableProcessors();
    private static final Semaphore FREE = new Semaphore(SIZE);
    private static final SoftReference<Engine> EMPTY = new SoftReference<>(null);

    /**
     * What nobody uses at the moment. There is one place for each processor, which is empty until somebody needs it, or
     * when the memory was needed for something else.
     */
    private static final List<SoftReference<Engine>> IDLE = new ArrayList<>(Collections.nCopies(SIZE, EMPTY));

    private EnginePool() {}

    /**
     * Calls an engine that has this template open.
     *
     * @throws PdfTemplateException if there is a mistake in what it was given
     * @throws IllegalStateException if the engine itself failed
     */
    static byte[] call(byte[] template, String name, byte[]... arguments) {
        FREE.acquireUninterruptibly();
        Engine engine = take(template);
        boolean isUsable = false;
        try {
            if (engine == null) {
                engine = new Engine();
            }
            engine.open(template);
            byte[] reply = engine.call(name, arguments);
            isUsable = true;
            return reply;
        } catch (PdfTemplateException e) {
            isUsable = true;
            throw e;
        } finally {
            // After any other failure, the engine can't be used again.
            giveBack(isUsable ? engine : null);
            FREE.release();
        }
    }

    private static synchronized Engine take(byte[] template) {
        for (int i = IDLE.size() - 1; i >= 0; i--) {
            Engine engine = IDLE.get(i).get();
            if (engine != null && engine.template() == template) {
                IDLE.remove(i);
                return engine;
            }
        }
        // This place is empty, or its engine has had nothing to do for the longest time.
        return IDLE.remove(0).get();
    }

    private static synchronized void giveBack(Engine engine) {
        if (engine == null) {
            IDLE.add(0, EMPTY);
        } else {
            IDLE.add(new SoftReference<>(engine));
        }
    }

    /** Only for tests. */
    static synchronized int idle() {
        return IDLE.size();
    }
}
