import { Badge, Callout, Card, Heading, Link, Pagination, Text } from '@fluxui-dev/react';
import type { PaginationProps } from '@fluxui-dev/react';
import { Head, router, usePage } from '@inertiajs/react';
import { useRef } from 'react';

import AnswerRequest from '@/components/AnswerRequest';
import TakeBack from '@/components/TakeBack';
import Terms from '@/components/Terms';
import AppLayout from '@/layouts/AppLayout';
import { answered, type State, type View, views } from '@/lib/access-requests';
import { day } from '@/lib/day';
import { rich, t } from '@/lib/i18n';

interface Dataset {
    id: string;
    title: string;
}

interface Request {
    id: string;
    reason: string;
    terms: string | null;
    created_at: string;
    answer: string | null;
    decided_at: string | null;
}

/** One for a dataset of this person. */
interface Received extends Request {
    /** Neither stays for ever of someone without an account. */
    name: string | null;
    email: string | null;
    is_guest: boolean;
    is_staff: boolean;
    decision: 'granted' | 'refused' | null;
    dataset: Dataset;
}

/** One that this person has sent. */
interface Sent extends Request {
    state: State;
    /** Not once they can no longer find it. */
    dataset: Dataset | null;
}

type List<Item> = PaginationProps['paginator'] & { data: Item[]; last_page: number };

type Props = { view: 'waiting' | 'answered'; requests: List<Received> } | { view: 'sent'; requests: List<Sent> };

const nothing: Record<View, () => string> = {
    waiting: () => t('No request waits for you.'),
    answered: () => t('You have not answered a request yet.'),
    sent: () => t('You have not asked for access yet.'),
};

/** Who asks for access to the datasets of this person, and what they have asked for themselves. */
export default function AccessRequests(props: Props) {
    const { view, requests } = props;
    const heading = useRef<HTMLHeadingElement>(null);
    // About a request that is not in the list any more.
    const problem = usePage().props.errors.decision;

    return (
        <AppLayout>
            <Head title={t('Requests for access')} />

            <div className="flex max-w-3xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1} ref={heading} tabIndex={-1} className="outline-none">
                        {t('Requests for access')}
                    </Heading>
                    <Text className="mt-2">
                        {t('People can ask for datasets that everyone may find. The owner decides about each request.')}
                    </Text>
                </div>

                <nav aria-label={t('Which requests')} className="flex flex-wrap gap-x-6 gap-y-2">
                    {(Object.keys(views) as View[]).map((name) => (
                        <Link
                            key={name}
                            href={`/access-requests?view=${name}`}
                            variant={name === view ? undefined : 'subtle'}
                            aria-current={name === view ? 'page' : undefined}
                        >
                            {t(views[name])}
                        </Link>
                    ))}
                </nav>

                {problem && (
                    <div role="alert">
                        <Callout variant="danger" heading={problem} />
                    </div>
                )}
                {requests.data.length === 0 ? (
                    <Text>{nothing[view]()}</Text>
                ) : (
                    <ul className="flex flex-col gap-4">
                        {props.view === 'sent'
                            ? props.requests.data.map((request) => (
                                  <li key={request.id}>
                                      <SentCard request={request} />
                                  </li>
                              ))
                            : props.requests.data.map((request) => (
                                  <li key={request.id}>
                                      <ReceivedCard request={request} onDecided={() => heading.current?.focus()} />
                                  </li>
                              ))}
                    </ul>
                )}
                {requests.last_page > 1 && (
                    <Pagination
                        paginator={requests}
                        onPageChange={(page) =>
                            router.get('/access-requests', { view, page }, { preserveScroll: false })
                        }
                    />
                )}
            </div>
        </AppLayout>
    );
}

function ReceivedCard({ request, onDecided }: { request: Received; onDecided: () => void }) {
    const name = request.name ?? t('Someone without an account');

    return (
        <Card size="sm" className="flex flex-col gap-4">
            <div className="flex flex-col gap-2">
                <div className="flex flex-wrap items-start justify-between gap-2">
                    <Heading level={2} className="min-w-0 wrap-anywhere">
                        {name}
                    </Heading>
                    {request.is_staff && <Badge size="sm">{t('Staff')}</Badge>}
                    {request.is_guest && request.name && <Badge size="sm">{t('No account')}</Badge>}
                </div>
                {request.email && (
                    <Text className="wrap-anywhere">
                        <Link href={`mailto:${request.email}`}>{request.email}</Link>
                    </Text>
                )}
                {request.is_guest && !request.decision && (
                    <Text size="sm">
                        {t(
                            'Nobody has checked this name and address. If you grant access, an invitation goes to the address, and only whoever reads it there gets in.',
                        )}
                    </Text>
                )}
                <About request={request} dataset={request.dataset} />
            </div>
            {request.decision ? (
                <Outcome request={request} state={request.decision} isOwner />
            ) : (
                <AnswerRequest id={request.id} name={name} onDecided={onDecided} />
            )}
        </Card>
    );
}

function SentCard({ request }: { request: Sent }) {
    return (
        <Card size="sm" className="flex flex-col gap-4">
            <div className="flex flex-col gap-2">
                <Heading level={2} className="wrap-anywhere">
                    {request.dataset ? (
                        <Link href={`/datasets/${request.dataset.id}`}>{request.dataset.title}</Link>
                    ) : (
                        t('A dataset that you cannot find any more')
                    )}
                </Heading>
                <About request={request} />
            </div>
            <Outcome request={request} state={request.state} />
            {request.state === 'waiting' && (
                <div>
                    <TakeBack path={`/access-requests/${request.id}`} label={t('Take the request back')} />
                </div>
            )}
        </Card>
    );
}

/** What was asked for and why. */
function About({ request, dataset }: { request: Request; dataset?: Dataset }) {
    const date = day(request.created_at);

    return (
        <>
            <Text size="sm" className="wrap-anywhere">
                {dataset
                    ? rich('For :dataset, asked on :date', {
                          dataset: <Link href={`/datasets/${dataset.id}`}>{dataset.title}</Link>,
                          date,
                      })
                    : t('Asked on :date', { date })}
            </Text>
            <Text variant="strong" className="whitespace-pre-line wrap-anywhere">
                {t('“:text”', { text: request.reason })}
            </Text>
            {request.terms && <Terms text={request.terms} />}
        </>
    );
}

function Outcome({ request, state, isOwner }: { request: Request; state: State; isOwner?: boolean }) {
    // The owner before this one may have answered.
    const forOwner = state === 'granted' ? t('Granted') : t('Refused');

    return (
        <div className="flex flex-col gap-1">
            <Text variant="strong">
                {isOwner && request.decided_at
                    ? t(':date: :what', { date: day(request.decided_at), what: forOwner })
                    : answered(state, request.decided_at)}
            </Text>
            {request.answer && (
                <Text className="whitespace-pre-line wrap-anywhere">{t('“:text”', { text: request.answer })}</Text>
            )}
        </div>
    );
}
