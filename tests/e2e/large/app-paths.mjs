// The pages' scripts import each other as `@/…`, which only their builder knows.
import { registerHooks } from 'node:module';

// The texts of the pages are written with JSX, which Node cannot read. The runs look at none of them.
const TEXTS = 'data:text/javascript,export const t = (text) => text; export const msg = t;';

const file = (name) => new URL(`../../../app/resources/js/${name}.ts`, import.meta.url).href;

registerHooks({
    resolve(specifier, context, next) {
        if (specifier === '@/lib/i18n') return { url: TEXTS, shortCircuit: true };
        return next(specifier.startsWith('@/') ? file(specifier.slice(2)) : specifier, context);
    },
});
