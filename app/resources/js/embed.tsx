/** The map of a public dataset on another website, in a frame. It knows nobody, and changes nothing. */

import '../css/app.css';
import { createRoot } from 'react-dom/client';

import Embed, { type EmbedPage } from '@/components/Embed';
import { loadLanguage } from '@/lib/i18n';
import { requestAsGuest } from '@/lib/reader-requests';

requestAsGuest();
const element = document.getElementById('embed')!;
const page = JSON.parse(element.dataset.page!) as EmbedPage;
void loadLanguage(document.documentElement.lang).then(() => createRoot(element).render(<Embed {...page} />));
