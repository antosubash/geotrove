import { Select, Text } from '@fluxui-dev/react';
import { useState } from 'react';

import CopyField from '@/components/CopyField';
import Fold, { FoldHeading } from '@/components/Fold';
import { embedLines } from '@/lib/embed-lines';
import { t } from '@/lib/i18n';

const HEIGHTS = ['300', '450', '600'];

/** The lines of HTML that put the map of a public dataset into another website. */
export default function OtherWebsites({ address, title }: { address: string | null; title: string }) {
    const [height, setHeight] = useState('450');
    if (!address) return null;

    return (
        <Fold label={t('Show on another website')}>
            <div className="flex flex-col gap-3">
                <FoldHeading>{t('Show on another website')}</FoldHeading>
                <Text>{t('Copy these lines into the page. Everyone who visits it sees the map.')}</Text>
                <Select
                    label={t('Height in pixels')}
                    value={height}
                    onValueChange={(chosen) => setHeight(String(chosen))}
                >
                    {HEIGHTS.map((value) => (
                        <Select.Option key={value} value={value}>
                            {value}
                        </Select.Option>
                    ))}
                </Select>
                <CopyField label={t('Lines of HTML')} value={embedLines(address, title, height)} />
            </div>
        </Fold>
    );
}
