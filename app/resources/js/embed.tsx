/** A public map, story or dashboard on another website, in a frame. It knows nobody, and changes nothing. */

import '../css/app.css';
import { createRoot } from 'react-dom/client';

import Embed, { type EmbedPage } from '@/components/Embed';
import EmbeddedPresentation, { type EmbeddedPresentationPage } from '@/components/EmbeddedPresentation';
import { loadLanguage } from '@/lib/i18n';
import { requestAsGuest } from '@/lib/reader-requests';

requestAsGuest(document.documentElement.lang);
const element = document.getElementById('embed')!;
const page = JSON.parse(element.dataset.page!) as EmbedPage | EmbeddedPresentationPage;
void loadLanguage(document.documentElement.lang).then(() =>
    createRoot(element).render('presentation' in page ? <EmbeddedPresentation {...page} /> : <Embed {...page} />),
);
