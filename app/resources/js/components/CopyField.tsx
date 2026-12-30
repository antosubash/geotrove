import { Input } from '@/components/ui';

import CopyButton from '@/components/CopyButton';
import { t } from '@/lib/i18n';

/**
 * A value to take somewhere else, such as a token, with a button that copies it, which says so only if the browser did.
 */
export default function CopyField({ label, value }: { label: string; value: string }) {
    return (
        <div className="flex flex-col gap-3">
            <Input
                label={label}
                value={value}
                readOnly
                className="[&_input]:font-mono"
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
