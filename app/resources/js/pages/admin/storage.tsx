import { Heading, Table, Text } from '@fluxui-dev/react';
import type { PaginationProps } from '@fluxui-dev/react';

import PagesOfList from '@/components/PagesOfList';
import { t } from '@/lib/i18n';
import { scrollsByKeyboard } from '@/lib/scrolls-by-keyboard';
import Person from '@/components/Person';
import AdminLayout from '@/layouts/AdminLayout';

interface Used {
    originals: string;
    derived: string;
    total: string;
}

interface Props {
    total: Used;
    unmeasured: number;
    owners: PaginationProps['paginator'] & { data: { id: number; name: string; email: string; used: Used }[] };
}

export default function Storage({ total, unmeasured, owners }: Props) {
    return (
        <AdminLayout title={t('Storage')}>
            <Heading size="xl" level={2}>
                {total.total}
            </Heading>
            <Text className="mt-1">
                {t(
                    ':originals of originals with their attachments, and :derived of map copies and photos. Unfinished uploads and imports are not counted.',
                    { originals: total.originals, derived: total.derived },
                )}
            </Text>
            {unmeasured > 0 && (
                <Text className="mt-1">
                    {t(
                        'Map copies of older versions are missing from these numbers. Versions without a known size: :count.',
                        { count: unmeasured },
                    )}
                </Text>
            )}

            {owners.data.length > 0 && (
                <>
                    <Table ref={scrollsByKeyboard} containerClassName="mt-6">
                        <Table.Columns>
                            <Table.Column>{t('Account')}</Table.Column>
                            <Table.Column align="end" className="max-sm:hidden">
                                {t('Originals')}
                            </Table.Column>
                            <Table.Column align="end" className="max-sm:hidden">
                                {t('Map copies')}
                            </Table.Column>
                            <Table.Column align="end">{t('Total')}</Table.Column>
                        </Table.Columns>
                        <Table.Rows>
                            {owners.data.map(({ id, name, email, used }) => (
                                <Table.Row key={id}>
                                    <Table.Cell>
                                        <Person name={name} email={email} />
                                    </Table.Cell>
                                    <Table.Cell align="end" className="max-sm:hidden">
                                        {used.originals}
                                    </Table.Cell>
                                    <Table.Cell align="end" className="max-sm:hidden">
                                        {used.derived}
                                    </Table.Cell>
                                    <Table.Cell align="end" variant="strong">
                                        {used.total}
                                    </Table.Cell>
                                </Table.Row>
                            ))}
                        </Table.Rows>
                    </Table>
                    <PagesOfList of={owners} />
                </>
            )}
        </AdminLayout>
    );
}
