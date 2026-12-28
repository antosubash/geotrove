import { Badge, Button, Card, Field, Heading, Input, Select, Switch, Text } from '@fluxui-dev/react';
import type { VisitOptions } from '@inertiajs/core';
import { router } from '@inertiajs/react';
import { useState } from 'react';
import type { FormEvent } from 'react';

import AdminLayout from '@/layouts/AdminLayout';
import { inUnit, toBytes, UNITS, type Unit } from '@/lib/byte-size';

interface Setting {
    name: string;
    description: string | null;
    /** Nothing when it is not set. Never a secret. */
    value: string | null;
    is_switch: boolean;
    is_changeable: boolean;
    /** A warning, which has a limit or is off. */
    can_be_off: boolean;
    /** A number of bytes, typed in MB, GB or TB. */
    is_size: boolean;
}

export default function Settings({ settings }: { settings: Setting[] }) {
    return (
        <AdminLayout title="Settings">
            <Text>
                A change takes effect at once, without a restart. Settings that decide where email goes or how the
                institute signs people in can only be changed on the server, because they could open private data.
            </Text>
            <ul className="mt-6 flex flex-col gap-4">
                {settings.map((setting) => (
                    <li key={setting.name}>
                        <Card>
                            <div className="flex flex-wrap items-center gap-2">
                                <Heading level={2}>{title(setting)}</Heading>
                                {!setting.is_changeable && <Badge size="sm">On the server only</Badge>}
                            </div>
                            <Text className="mt-1">{setting.description}</Text>
                            <div className="mt-4">
                                {setting.is_changeable ? (
                                    <Change setting={setting} />
                                ) : (
                                    <Text variant="strong" className="wrap-anywhere">
                                        {setting.value ?? 'Not set'}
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

function title({ name }: Setting) {
    return name.charAt(0).toUpperCase() + name.slice(1).replaceAll('_', ' ');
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
                label={setting.value === 'true' ? 'On' : 'Off'}
                aria-label={title(setting)}
                checked={setting.value === 'true'}
                error={error}
                onCheckedChange={(on) => save(String(on))}
            />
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
            <div className={setting.is_size ? 'min-w-28 flex-1' : 'min-w-48 flex-1'}>
                {/* Written out, because `error` on the input would build it anew and take the keyboard focus away. */}
                <Field error={error}>
                    <Input
                        aria-label={title(setting)}
                        inputMode={setting.is_size ? 'decimal' : 'numeric'}
                        value={typed}
                        placeholder={setting.can_be_off ? 'Off' : 'Not set'}
                        onChange={(event) => setTyped(event.target.value)}
                    />
                    <Field.Error />
                </Field>
            </div>
            {setting.is_size && (
                <Select
                    aria-label={`Unit of ${title(setting)}`}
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
                Save
            </Button>
            <Button variant="ghost" onClick={() => !sending && router.delete(address, options)}>
                Use the default
            </Button>
            {setting.can_be_off && setting.value !== null && (
                <Button variant="ghost" onClick={() => save('false')}>
                    Turn off
                </Button>
            )}
        </form>
    );
}
