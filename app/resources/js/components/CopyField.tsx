import { Input } from '@fluxui-dev/react';

import CopyButton from '@/components/CopyButton';
import { t } from '@/lib/i18n';

/**
 * A value to take somewhere else, such as a token, with a button that copies it. The button that Flux puts into a field
 * says that it copied also when the browser gave it no clipboard.
 */
export default function CopyField({ label, value }: { label: string; value: string }) {
    return (
        <div className="flex flex-col gap-3">
            <Input
                label={label}
                value={value}
                readOnly
                className="font-mono"
                onFocus={(event) => event.target.select()}
            />
            <div className="flex flex-wrap items-center gap-3">
                <CopyButton
                    value={() => value}
                    label={t('Copy')}
                    done={t('Copied')}
                    refused={t('Your browser did not copy it. Copy it from here.')}
                />
            </div>
        </div>
    );
}
