import { Select, Text } from '@fluxui-dev/react';
import { useState } from 'react';

import CopyField from '@/components/CopyField';
import Fold, { FoldHeading } from '@/components/Fold';
import { embedLines } from '@/lib/embed-lines';
import { t } from '@/lib/i18n';

type Props = {
    /** Of the frame, or `null` for what is not public. */
    address: string | null;
    title: string;
    /** What visitors of the other website will see. Without it, it says that they see the map. */
    text?: string;
    /** In pixels, to choose from. */
    heights?: string[];
    initial?: string;
};

/** The lines of HTML that put something public into another website. */
export default function OtherWebsites({
    address,
    title,
    text,
    heights = ['300', '450', '600'],
    initial = '450',
}: Props) {
    const [height, setHeight] = useState(initial);
    if (!address) return null;

    return (
        <Fold label={t('Show on another website')}>
            <div className="flex flex-col gap-3">
                <FoldHeading>{t('Show on another website')}</FoldHeading>
                <Text>{text ?? t('Copy these lines into the page. Everyone who visits it sees the map.')}</Text>
                <Select
                    label={t('Height in pixels')}
                    value={height}
                    onValueChange={(chosen) => setHeight(String(chosen))}
                >
                    {heights.map((value) => (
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
