import CopyButton from '@/components/CopyButton';
import { t } from '@/lib/i18n';

/** Copies the address of a page of this platform. Having the address gives nobody access to what it shows. */
export default function CopyLink({ path }: { path: string }) {
    return (
        <CopyButton
            value={() => new URL(path, window.location.origin).href}
            label={t('Copy link')}
            done={t('Link copied')}
            refused={t('Your browser did not copy it. Copy the link from here.')}
        />
    );
}
