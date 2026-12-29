import { Popover } from '@base-ui/react/popover';
import { Button, Dropdown, Input } from '@fluxui-dev/react';
import { ChevronDownIcon, SparklesIcon } from '@fluxui-dev/react/icons';
import { type ComponentProps, type ReactNode, useState } from 'react';

import CatalogQuestion from '@/components/CatalogQuestion';
import { KINDS } from '@/components/DatasetList';
import type { Provider } from '@/lib/asking';
import { t } from '@/lib/i18n';
import { licenceName } from '@/lib/licence';
import { years } from '@/lib/years';

/** As the address has them. An empty one narrows nothing. */
export interface Filters {
    q: string;
    bbox: string;
    from: string;
    to: string;
    kind: string;
    keyword: string;
    licence: string;
    sort: string;
}

/** A button for each filter, which opens its field and says what is set. */
export default function CatalogFilters({
    filters,
    question,
    licences,
    keywords,
    onChange,
}: {
    filters: Filters;
    /** Who gets a question. Nothing for guests, and while no provider is set. */
    question: Provider | null;
    licences: string[];
    keywords: string[];
    onChange: (changed: Partial<Filters>) => void;
}) {
    const [open, setOpen] = useState<'question' | 'keyword' | 'dates' | null>(null);
    const field = (name: NonNullable<typeof open>) => ({
        open: open === name,
        onOpenChange: (opened: boolean) => setOpen(opened ? name : null),
    });
    const change = (changed: Partial<Filters>) => {
        setOpen(null);
        onChange(changed);
    };
    // A licence from the address that no dataset here has still has to be in sight.
    const offered = filters.licence && !licences.includes(filters.licence) ? [filters.licence, ...licences] : licences;

    return (
        <div className="flex flex-wrap gap-2" role="group" aria-label={t('Filters')}>
            {question && (
                <Field name={t('Ask')} icon={SparklesIcon} keepMounted {...field('question')}>
                    {/* What was left out of the answer is said there, so the field stays open for that. */}
                    <CatalogQuestion asked={question} onAnswer={(leftOut) => leftOut.length === 0 && setOpen(null)} />
                </Field>
            )}
            <Choice
                name={t('Type')}
                value={filters.kind}
                options={Object.entries(KINDS).map(([kind, name]) => [kind, t(name)])}
                onChange={(kind) => change({ kind })}
            />
            <Choice
                name={t('Licence')}
                value={filters.licence}
                options={offered.map((licence) => [licence, licenceName(licence)])}
                onChange={(licence) => change({ licence })}
            />
            <Field name={t('Keyword')} value={filters.keyword} {...field('keyword')}>
                <Fields onSubmit={(fields) => change({ keyword: text(fields, 'keyword') })}>
                    <Input
                        name="keyword"
                        label={t('Keyword')}
                        list="catalog-keywords"
                        defaultValue={filters.keyword}
                        maxLength={255}
                        autoComplete="off"
                    />
                    <datalist id="catalog-keywords">
                        {keywords.map((keyword) => (
                            <option key={keyword} value={keyword} />
                        ))}
                    </datalist>
                </Fields>
            </Field>
            <Field name={t('Dates')} value={years(filters.from, filters.to) ?? ''} {...field('dates')}>
                <Fields onSubmit={(fields) => change({ from: text(fields, 'from'), to: text(fields, 'to') })}>
                    <Input type="date" name="from" label={t('Data from')} defaultValue={filters.from} />
                    <Input type="date" name="to" label={t('Data to')} defaultValue={filters.to} />
                </Fields>
            </Field>
        </div>
    );
}

function text(fields: FormData, name: string): string {
    const value = fields.get(name);

    return typeof value === 'string' ? value : '';
}

/** A filter with a few values to choose from. */
function Choice({
    name,
    value,
    options,
    onChange,
}: {
    name: string;
    value: string;
    options: [value: string, label: string][];
    onChange: (value: string) => void;
}) {
    return (
        <Dropdown align="start">
            <Dropdown.Trigger>
                <FilterButton name={name} value={options.find(([option]) => option === value)?.[1] ?? value} />
            </Dropdown.Trigger>
            <Dropdown.Menu className="max-h-[min(24rem,60dvh)] max-w-80 overflow-y-auto">
                <Dropdown.RadioGroup value={value} onValueChange={onChange}>
                    <Dropdown.Radio value="">{t('Any')}</Dropdown.Radio>
                    {options.map(([option, label]) => (
                        <Dropdown.Radio key={option} value={option}>
                            {label}
                        </Dropdown.Radio>
                    ))}
                </Dropdown.RadioGroup>
            </Dropdown.Menu>
        </Dropdown>
    );
}

/** A filter with fields of its own. */
function Field({
    name,
    value = '',
    icon,
    open,
    onOpenChange,
    keepMounted = false,
    children,
}: {
    name: string;
    value?: string;
    icon?: ComponentProps<typeof Button>['icon'];
    open: boolean;
    onOpenChange: (open: boolean) => void;
    /** Closed, it keeps what was typed, and goes on with what it does. */
    keepMounted?: boolean;
    children: ReactNode;
}) {
    return (
        <Popover.Root open={open} onOpenChange={onOpenChange}>
            <Popover.Trigger render={<FilterButton name={name} value={value} icon={icon} />} />
            <Popover.Portal keepMounted={keepMounted}>
                <Popover.Positioner className="z-50" align="start" sideOffset={6} collisionPadding={12}>
                    <Popover.Popup
                        aria-label={name}
                        className="max-h-(--available-height) w-80 max-w-(--available-width) overflow-y-auto rounded-xl border border-zinc-200 bg-white p-4 shadow-lg dark:border-zinc-600 dark:bg-zinc-800"
                    >
                        {children}
                    </Popover.Popup>
                </Popover.Positioner>
            </Popover.Portal>
        </Popover.Root>
    );
}

function Fields({ onSubmit, children }: { onSubmit: (fields: FormData) => void; children: ReactNode }) {
    return (
        <form
            className="flex flex-col gap-4"
            onSubmit={(event) => {
                event.preventDefault();
                onSubmit(new FormData(event.currentTarget));
            }}
        >
            {children}
            <Button type="submit" variant="primary">
                {t('Apply')}
            </Button>
        </form>
    );
}

function FilterButton({ name, value, ...props }: { name: string; value: string } & ComponentProps<typeof Button>) {
    return (
        <Button
            {...props}
            variant={value ? 'primary' : 'outline'}
            iconTrailing={ChevronDownIcon}
            aria-label={value ? `${name}: ${value}` : undefined}
            className="h-11 max-w-full rounded-full px-3 max-lg:shadow-md lg:h-9"
        >
            <span className="max-w-40 truncate">{value || name}</span>
        </Button>
    );
}
