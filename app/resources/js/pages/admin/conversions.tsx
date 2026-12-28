import { Table, Text } from '@fluxui-dev/react';
import type { PaginationProps } from '@fluxui-dev/react';

import PagesOfList from '@/components/PagesOfList';
import { t } from '@/lib/i18n';
import { scrollsByKeyboard } from '@/lib/scrolls-by-keyboard';
import Person from '@/components/Person';
import AdminLayout from '@/layouts/AdminLayout';
import { dayAndTime } from '@/lib/day';

interface Failure {
    owner: string;
    email: string;
    size: string;
    reason: string | null;
    imported: boolean;
    failed_at: string;
}

interface Props {
    failures: PaginationProps['paginator'] & { data: Failure[] };
}

export default function Conversions({ failures }: Props) {
    return (
        <AdminLayout title={t('Failed conversions')}>
            {failures.data.length === 0 ? (
                <Text>{t('No conversion has failed.')}</Text>
            ) : (
                <>
                    <Table ref={scrollsByKeyboard}>
                        <Table.Columns>
                            <Table.Column>{t('Owner and reason')}</Table.Column>
                            <Table.Column align="end" className="max-sm:hidden">
                                {t('File size')}
                            </Table.Column>
                            <Table.Column className="max-sm:hidden">{t('Failed')}</Table.Column>
                        </Table.Columns>
                        <Table.Rows>
                            {failures.data.map((failure, index) => (
                                // Nothing else tells two failures apart: the page gets no id, because that is private too.
                                <Table.Row key={index}>
                                    <Table.Cell>
                                        <Person name={failure.owner} email={failure.email} />
                                        <Text className="mt-1 wrap-anywhere whitespace-normal">{reason(failure)}</Text>
                                        <Text size="sm" className="mt-1 sm:hidden">
                                            {failure.size} · {dayAndTime(failure.failed_at)}
                                        </Text>
                                    </Table.Cell>
                                    <Table.Cell align="end" className="max-sm:hidden">
                                        {failure.size}
                                    </Table.Cell>
                                    <Table.Cell className="max-sm:hidden">{dayAndTime(failure.failed_at)}</Table.Cell>
                                </Table.Row>
                            ))}
                        </Table.Rows>
                    </Table>
                    <PagesOfList of={failures} />
                </>
            )}
        </AdminLayout>
    );
}

function reason({ reason, imported }: Failure) {
    if (imported) {
        return t('The import from Zenodo failed. Only the owner sees why, because the reason can name a file.');
    }

    return reason ?? t('Something went wrong on the server. Its log says more.');
}
