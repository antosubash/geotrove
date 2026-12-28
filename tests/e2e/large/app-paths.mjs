// The pages' scripts import each other as `@/…`, which only their builder knows.
import { registerHooks } from 'node:module';

registerHooks({
    resolve: (specifier, context, next) =>
        specifier.startsWith('@/')
            ? next(new URL(`../../../app/resources/js/${specifier.slice(2)}.ts`, import.meta.url).href, context)
            : next(specifier, context),
});
