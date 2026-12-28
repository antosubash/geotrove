import { Badge, Button, Card, Field, Heading, Input, Select, Switch, Text, Textarea } from '@fluxui-dev/react';
import type { VisitOptions } from '@inertiajs/core';
import { router, usePage } from '@inertiajs/react';
import { useState } from 'react';
import type { FormEvent } from 'react';

import { InstituteLogo } from '@/components/Institute';
import { LANGUAGES } from '@/components/LanguageSwitch';
import AdminLayout from '@/layouts/AdminLayout';
import { t } from '@/lib/i18n';
import { inUnit, toBytes, UNITS, type Unit } from '@/lib/byte-size';

interface Setting {
    name: string;
    title: string;
    description: string | null;
    /** Nothing when it is not set. Never a secret. */
    value: string | null;
    is_switch: boolean;
    /** Any text instead of a number. */
    is_text: boolean;
    has_many_lines: boolean;
    /** Sent as a file. */
    is_picture: boolean;
    is_changeable: boolean;
    /** A warning, which has a limit or is off. */
    can_be_off: boolean;
    /** A number of bytes, typed in MB, GB or TB. */
    is_size: boolean;
    /** The only values that it can have, if there are only a few. */
    choices: string[];
}

export default function Settings({ settings }: { settings: Setting[] }) {
    return (
        <AdminLayout title={t('Settings')}>
            <Text>
                {t(
                    'A change takes effect at once, without a restart. Settings that decide where email goes or how the institute signs people in can only be changed on the server, because they could open private data.',
                )}
            </Text>
            <ul className="mt-6 flex flex-col gap-4">
                {settings.map((setting) => (
                    <li key={setting.name}>
                        <Card>
                            <div className="flex flex-wrap items-center gap-2">
                                <Heading level={2}>{setting.title}</Heading>
                                {!setting.is_changeable && <Badge size="sm">{t('On the server only')}</Badge>}
                            </div>
                            <Text className="mt-1">{setting.description}</Text>
                            <div className="mt-4">
                                {setting.is_picture ? (
                                    <Picture setting={setting} />
                                ) : setting.is_changeable ? (
                                    <Change setting={setting} />
                                ) : (
                                    <Text variant="strong" className="wrap-anywhere">
                                        {setting.value ?? t('Not set')}
                                    </Text>
                                )}
                            </div>
                        </Card>
                    </li>
                ))}
            </ul>
        </AdminLayout>
    );
}

function Change({ setting }: { setting: Setting }) {
    const [typed, setTyped] = useState(setting.is_size ? inUnit(setting.value).number : (setting.value ?? ''));
    const [unit, setUnit] = useState<Unit>(inUnit(setting.is_size ? setting.value : null).unit);
    const [error, setError] = useState<string>();
    const [sending, setSending] = useState(false);
    const address = `/admin/settings/${setting.name}`;

    // Nothing is disabled while a change is on its way, because that would take the keyboard focus away.
    const options: VisitOptions = {
        preserveScroll: true,
        onStart: () => setSending(true),
        // Also called for an error page, which has no settings.
        onSuccess: ({ props }) => {
            const saved = (props.settings as Setting[] | undefined)?.find(({ name }) => name === setting.name);
            if (setting.is_size) {
                const size = inUnit(saved?.value ?? null);
                setTyped(size.number);
                setUnit(size.unit);
            } else {
                setTyped(saved?.value ?? '');
            }
            setError(undefined);
        },
        onError: (errors) => setError(errors.value),
        onFinish: () => setSending(false),
    };

    function save(value: string) {
        if (!sending) {
            router.patch(address, { value }, options);
        }
    }

    if (setting.is_switch) {
        return (
            <Switch
                align="start"
                label={setting.value === 'true' ? t('On') : t('Off')}
                aria-label={setting.title}
                checked={setting.value === 'true'}
                error={error}
                onCheckedChange={(on) => save(String(on))}
            />
        );
    }

    if (setting.choices.length > 0) {
        return (
            <Select
                aria-label={setting.title}
                value={setting.value ?? undefined}
                error={error}
                onValueChange={(value) => save(String(value))}
                className="max-w-xs"
            >
                {setting.choices.map((choice) => (
                    <Select.Option key={choice} value={choice}>
                        {LANGUAGES[choice as keyof typeof LANGUAGES] ?? choice}
                    </Select.Option>
                ))}
            </Select>
        );
    }

    return (
        <form
            className="flex max-w-xl flex-wrap items-start gap-2"
            onSubmit={(event: FormEvent) => {
                event.preventDefault();
                save(setting.is_size ? toBytes(typed, unit) : typed);
            }}
        >
            {/* Narrower beside a unit, so that both fit on one line of a phone. */}
            <div
                className={setting.has_many_lines ? 'w-full' : setting.is_size ? 'min-w-28 flex-1' : 'min-w-48 flex-1'}
            >
                {/* Written out, because `error` on the input would build it anew and take the keyboard focus away. */}
                <Field error={error}>
                    {setting.has_many_lines ? (
                        <Textarea
                            aria-label={setting.title}
                            rows={8}
                            value={typed}
                            placeholder={t('Not set')}
                            onChange={(event) => setTyped(event.target.value)}
                        />
                    ) : (
                        <Input
                            aria-label={setting.title}
                            inputMode={setting.is_text ? 'text' : setting.is_size ? 'decimal' : 'numeric'}
                            value={typed}
                            placeholder={setting.can_be_off ? t('Off') : t('Not set')}
                            onChange={(event) => setTyped(event.target.value)}
                        />
                    )}
                    <Field.Error />
                </Field>
            </div>
            {setting.is_size && (
                <Select
                    aria-label={t('Unit of :name', { name: setting.title })}
                    className="w-24"
                    value={unit}
                    onValueChange={(chosen) => setUnit(chosen as Unit)}
                >
                    {Object.keys(UNITS).map((name) => (
                        <Select.Option key={name} value={name}>
                            {name}
                        </Select.Option>
                    ))}
                </Select>
            )}
            <Button type="submit" variant="primary" disabled={typed.trim() === ''}>
                {t('Save')}
            </Button>
            {(!setting.is_text || setting.value !== null) && (
                <Button variant="ghost" onClick={() => !sending && router.delete(address, options)}>
                    {setting.is_text ? t('Remove') : t('Use the default')}
                </Button>
            )}
            {setting.can_be_off && setting.value !== null && (
                <Button variant="ghost" onClick={() => save('false')}>
                    {t('Turn off')}
                </Button>
            )}
        </form>
    );
}

/** Laravel answers a much larger form with an error page, so this is said before it is sent. */
const LARGEST_PICTURE = 2048 * 1024;

function Picture({ setting }: { setting: Setting }) {
    const { institute } = usePage().props;
    const [error, setError] = useState<string>();
    const [sending, setSending] = useState(false);
    // A new control for each change, because the old one goes on naming its file.
    const [changes, setChanges] = useState(0);
    const address = `/admin/settings/${setting.name}`;

    const options: VisitOptions = {
        preserveScroll: true,
        onStart: () => setSending(true),
        onSuccess: () => {
            setError(undefined);
            setChanges((count) => count + 1);
        },
        onError: (errors) => setError(errors.value),
        onFinish: () => setSending(false),
    };

    return (
        <div className="flex max-w-xl flex-col items-start gap-3">
            {institute?.logo && <InstituteLogo institute={institute} className="max-h-20 max-w-full" />}
            <Field error={error} className="w-full">
                <Input
                    key={changes}
                    type="file"
                    aria-label={setting.title}
                    accept="image/png,image/jpeg"
                    onChange={(event) => {
                        const file = event.target.files?.[0];
                        // Chosen again after a mistake, the same file must count as a change.
                        event.target.value = '';
                        if (sending) return;
                        if (file && file.size > LARGEST_PICTURE) {
                            setError(t('This file is larger than 2 MB.'));
                        } else if (file) {
                            router.post(address, { value: file }, options);
                        }
                    }}
                />
                <Field.Error />
            </Field>
            {sending && <Text role="status">{t('Uploading…')}</Text>}
            {setting.value !== null && (
                <Button variant="ghost" onClick={() => !sending && router.delete(address, options)}>
                    {t('Remove')}
                </Button>
            )}
        </div>
    );
}
