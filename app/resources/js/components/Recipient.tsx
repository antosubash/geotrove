import { Input, Radio, Select } from '@/components/ui';
import { usePage } from '@inertiajs/react';
import { useState } from 'react';
import { t } from '@/lib/i18n';

interface Props {
    /** The names of the groups that this person may choose. */
    groups: string[];
    label: string;
    /** Says more about the address of a person. */
    description: string;
    /** With every change of the address, and empty once a group is chosen instead. */
    onAddress?: (address: string) => void;
}

/** Asks for the address of a person or, if there are groups to choose from, for one of those. */
export default function Recipient({ groups, label, description, onAddress }: Props) {
    const { errors } = usePage().props;
    const [wantsGroup, setWantsGroup] = useState(false);
    const isGroup = wantsGroup && groups.length > 0;

    return (
        <>
            {groups.length > 0 && (
                <Radio.Group
                    label={label}
                    value={isGroup ? 'group' : 'person'}
                    // What it goes back to when its form is emptied.
                    defaultValue="person"
                    onValueChange={(kind) => {
                        setWantsGroup(kind === 'group');
                        onAddress?.('');
                    }}
                >
                    <Radio value="person" label={t('A person')} />
                    <Radio
                        value="group"
                        label={t('A group')}
                        description={t(
                            'Everyone in it, also those who join later. Whoever leaves the group loses access.',
                        )}
                    />
                </Radio.Group>
            )}
            {isGroup ? (
                <Select name="group" label={t('Group')} placeholder={t('Choose a group')} required>
                    {groups.map((group) => (
                        <Select.Option key={group} value={group}>
                            {group}
                        </Select.Option>
                    ))}
                </Select>
            ) : (
                <Input
                    name="email"
                    type="email"
                    label={t('Email address')}
                    description={description}
                    required
                    // The last group may be gone by the time that a form with it is refused.
                    error={errors.email ?? (groups.length === 0 ? errors.group : undefined)}
                    onChange={(event) => onAddress?.(event.target.value)}
                />
            )}
        </>
    );
}
