import { Badge, Button, Card, Field, Heading, Input, Switch, Text } from '@fluxui-dev/react';
import type { VisitOptions } from '@inertiajs/core';
import { router } from '@inertiajs/react';
import { useState } from 'react';
import type { FormEvent } from 'react';

import AdminLayout from '@/layouts/AdminLayout';

interface Setting {
    name: string;
    description: string | null;
    /** Nothing when it is not set. Never a secret. */
    value: string | null;
    /** The value as people read it, such as "1 GB", if it is a number of bytes. */
    size: string | null;
    is_switch: boolean;
    is_changeable: boolean;
    /** A warning, which has a limit or is off. */
    can_be_off: boolean;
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
    const [typed, setTyped] = useState(setting.value ?? '');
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
            setTyped(saved?.value ?? '');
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
                save(typed);
            }}
        >
            <div className="min-w-48 flex-1">
                {/* Written out, because `error` on the input would build it anew and take the keyboard focus away. */}
                <Field error={error}>
                    <Input
                        aria-label={title(setting)}
                        inputMode="numeric"
                        value={typed}
                        placeholder={setting.can_be_off ? 'Off' : 'Not set'}
                        onChange={(event) => setTyped(event.target.value)}
                    />
                    <Field.Error />
                </Field>
                {setting.size && (
                    <Text size="sm" className="mt-1">
                        Now {setting.size}
                    </Text>
                )}
            </div>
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
