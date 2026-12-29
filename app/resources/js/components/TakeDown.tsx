import { Button, Heading, Modal, Text } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';

import { t } from '@/lib/i18n';

/** Ends the publishing of a map, a story or a dashboard. For its author, and for the owner of its project. */
export default function TakeDown({ id, isAuthor }: { id: string; isAuthor: boolean }) {
    return (
        <Modal
            trigger={<Button className="self-start">{t('Take down')}</Button>}
            aria-label={t('Take it down')}
            className="w-full max-w-lg"
        >
            <Form action={`/presentations/${id}/publish`} method="delete" className="flex flex-col gap-6">
                <div className="flex flex-col gap-2">
                    <Heading size="lg" level={2}>
                        {t('Take it down?')}
                    </Heading>
                    <Text>
                        {isAuthor
                            ? t('Nobody else sees it any more. You keep your draft and can publish it again.')
                            : t(
                                  'Nobody sees it in your project any more, and neither do you. Its author keeps the draft and can publish it again while they may add to the project.',
                              )}
                    </Text>
                </div>
                <div className="flex flex-wrap justify-end gap-3">
                    <Modal.Close>
                        <Button variant="ghost">{t('Cancel')}</Button>
                    </Modal.Close>
                    <Button type="submit" variant="primary">
                        {t('Take down')}
                    </Button>
                </div>
            </Form>
        </Modal>
    );
}
