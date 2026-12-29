# Sample privacy notice

**This is a sample, not legal advice.** It is a starting point for the notice that your institute writes about its own Geotrove, for example under the General Data Protection Regulation (GDPR). Your data protection officer or a lawyer must check it before you publish it.

The page `/privacy` shows two parts. The upper one is your notice, from the setting `privacy_notice`. The lower one, "What Geotrove stores", comes with the software. So the sample does not repeat every detail, and covers what the software cannot know: who is responsible, why, on which legal basis, for how long, and which rights people have.

## Use it

1. Copy the text below in the languages you need. The setting holds one text, so put several languages below each other. It may have 20,000 characters, and both samples together have about 16,000.
2. Replace everything in `[square brackets]`, and delete what does not apply. Where the brackets offer a choice, keep one.
3. Compare every sentence, above all those that begin with "We" or "Wir", with what you really do. Think of your mail server, the logs of your web server, your backups and other systems that get the data.
4. Have it checked. Then delete its first line, which says that it is a sample.
5. An administrator pastes it into **Privacy notice** on the settings page. Or, on the server:

   ```sh
   docker compose exec app geotrove settings:set privacy_notice "$(cat notice.txt)"
   ```

It is shown as plain text, with your line breaks. Bold text and links do not work there.

These points need a decision of your own:

- **Access log.** Geotrove deletes no lines from it by itself, and has no command for it. Lines also stay when a dataset is deleted.
- **Failed emails, old invitations and requests for access that ended without an answer** go after 30 days, or after the days in the setting `leftovers_days`. If you change it, change the notice.
- **Backups** keep removed files until you delete the backup folder and its copies and make a new one, as [Backups](backups.md#protect-them) says. Name a period only if you do that.
- **Transfer abroad.** The outside map backgrounds that readers can choose come from providers outside the European Economic Area, such as Esri in the United States and the OpenStreetMap Foundation in the United Kingdom. Think of them when you keep one of the two sentences about other countries.
- **Personal data inside uploaded files**, such as names in a table, or faces and number plates in photos. Those people do not read your notice when they are photographed, so ask what else you must tell them.

When Geotrove changes what it stores, the lower part of the page changes with the update. Read it again then, and check whether your notice still fits. The German sample sums up that part, so check it with extra care.

## English

```text
[SAMPLE: replace everything in square brackets, have the text checked, then delete this line.]

PRIVACY NOTICE

Last changed: [date]

1. Who is responsible
[Name of the institute]
[Street, postcode, town, country]
Email: [address]
Phone: [number]

Our data protection officer: [name or office, email address, postal address]

2. What this notice covers
We use Geotrove to store, share and show geographic research data. This notice says why we process personal data for that, and which rights you have. Below it, under "What Geotrove stores", you find in detail which data the software keeps and who sees it.

3. Why we process your data, and on which legal basis
- To give you an account and access to datasets: your name, email address, login data and access rights. Legal basis: [Article 6(1)(e) GDPR, a task in the public interest, with (law) / Article 6(1)(b) GDPR, a contract with you / Article 6(1)(f) GDPR, our legitimate interest in working together on research data].
- To let you ask the owner of a dataset for access: what you write, your name and your email address. Legal basis: [as above].
- To send you emails about your account and about datasets: your name and email address. Legal basis: [as above]. You can turn off emails about shared datasets, requests for access and finished files on your account page.
- To let the owners of datasets see who opened and downloaded them: the access log, with your name, the action and the time. From it we also count, without names, how often datasets are used. Legal basis: [Article 6(1)(f) GDPR, our legitimate interest in knowing how protected data is used / other].
- To run the system safely and prevent misuse: your network address, the kind of browser and the pages you ask for. Legal basis: [Article 6(1)(f) GDPR, our legitimate interest in a safe system / other].
- To look into reports about photos: what you write, and your email address if you have no account and leave one to get an answer. Legal basis: [Article 6(1)(f) GDPR, our legitimate interest in protecting the people in photos / other].
- To keep and show research data that contains personal data, such as names in a table or people in a photo. Legal basis: [name it, for example Article 6(1)(e) or (f) GDPR together with the law on research that applies to you].

4. Do you have to give us data?
You can open public datasets without an account. For an account we need a name and an email address. Without them we cannot give you one.

5. Who receives your data
- Other users, as described below under "Who sees your name" and "Access log".
- Our administrators, and [the company or department that runs the server].
- [Name of the email provider], which delivers our emails.
- [Name of the sign-in provider, such as our own sign-in system, Microsoft or Google], if you log in with an institute account.
- [Name of the AI provider], if someone asks for a draft by AI: the title, description and keywords of the dataset, and names from its file, such as those of columns. It does not learn who asked. [Delete this line if you use no AI provider, or a server of your own.]
- [Name of the AI provider], if someone asks the catalog a question: the question and the date. It does not learn who asked. [Delete this line if you use no AI provider, or a server of your own.]
- The OpenStreetMap Foundation, Esri or OpenTopoMap, only if you choose one of their maps as the background of a map: your browser then asks them for it directly. The one you choose learns which part of the world you look at, your network address, the kind of browser and its language, and the address of our system.
- [Others, or delete this line.]
[We do not sell your data.]
[We do not transfer data to countries outside the European Economic Area. / Data is transferred to (country), because (reason). It is protected by (adequacy decision, standard contractual clauses). You can get a copy from (address).]
Everyone in the world can open what is public, and then also sees the name of its owner. The same holds for the name of someone who lets everyone find a dataset.
When someone who can open a dataset uses an AI assistant, the company that runs the assistant receives what it reads. That can include your name and personal data in the files. The owner of a dataset decides whether assistants may read it. Public datasets are always open to them.

6. How long we keep it
- Your account: until you close it, or until [rule, such as 12 months after you leave the institute].
- Datasets and photos: until their owner deletes them[, or until (rule)].
- What you write when you ask for access to a dataset, and the answer: until the dataset is deleted or you close your account. If you have no account, your name and address go 30 days after the answer, and a request without an answer ends after 90 days.
- What you write when you report a photo: until its collection is deleted. If you have no account and leave an email address, that goes as soon as someone has decided about the report and we have told you.
- The access log: [period and reason. The software does not delete it by itself]. If your account is closed, most lines stay without your name. The page says below which lines keep it.
- Emails that could not be sent, invitations that were used or have run out, and requests for access that ended without an answer: 30 days.
- The logs of our servers: [period].
- Backups: [period]. Until then, they can still hold data that was removed.

7. Cookies
We only use cookies that are needed to log you in, to keep you logged in and to protect forms. We do not use advertising or tracking.

8. Your rights
You have the right to ask us which data we hold about you and to get a copy, to have wrong data corrected, to have data deleted, to have its use restricted, and to receive data that you gave us in a structured, commonly used and machine-readable format, each as far as the law provides for it.
If we process data because you agreed to it, you can withdraw that at any time. What was done until then stays lawful.
On your account page you can change your name and email address, unless they come from our own sign-in, and close your account. While you still own datasets or projects, write to us. For everything else, also write to us: [email address].
If you recognise yourself, your home or your vehicle in a photo, or find your data in a dataset, report the photo on its page or write to us, with the address of the page.
You can complain to a data protection authority, for example to the one responsible for us: [name, address, website].

9. YOUR RIGHT TO OBJECT
When we process your data for a task in the public interest or for a legitimate interest, you can object at any time, for reasons that arise from your particular situation (Article 21 GDPR). Write to [email address].

10. Automated decisions
We make no decisions about you by automated means alone, and create no profiles. A program looks for faces and number plates in uploaded photos in order to cover them. It does not recognise who someone is, and it can miss some. The photo as the camera made it is kept beside the covered copy.
```

## Deutsch

```text
[MUSTER: Alles in eckigen Klammern ersetzen, den Text prüfen lassen, dann diese Zeile löschen.]

DATENSCHUTZERKLÄRUNG

Stand: [Datum]

1. Wer verantwortlich ist
[Name des Instituts]
[Straße, Postleitzahl, Ort, Land]
E-Mail: [Adresse]
Telefon: [Nummer]

Unsere Datenschutzbeauftragte oder unser Datenschutzbeauftragter: [Name oder Stelle, E-Mail-Adresse, Postanschrift]

2. Worum es geht
Mit Geotrove speichern, teilen und zeigen wir geografische Forschungsdaten. Diese Erklärung sagt, warum wir dafür personenbezogene Daten verarbeiten und welche Rechte Sie haben. Darunter steht auf Englisch unter „What Geotrove stores“ im Einzelnen, welche Daten die Software speichert und wer sie sieht. Das Wichtigste daraus steht auch hier.

3. Welche Daten wir verarbeiten, warum und auf welcher Rechtsgrundlage
- Damit Sie ein Konto und Zugang zu Datensätzen haben: Name, E-Mail-Adresse, Anmeldedaten und Zugriffsrechte. Ihr Passwort speichern wir nur als Hash, aus dem es sich nicht ablesen lässt. Rechtsgrundlage: [Art. 6 Abs. 1 lit. e DSGVO, Aufgabe im öffentlichen Interesse, in Verbindung mit (Gesetz) / Art. 6 Abs. 1 lit. b DSGVO, Vertrag mit Ihnen / Art. 6 Abs. 1 lit. f DSGVO, unser berechtigtes Interesse an der Zusammenarbeit mit Forschungsdaten].
- Damit Sie um Zugang zu einem Datensatz bitten können: was Sie schreiben, Ihr Name und Ihre E-Mail-Adresse. Rechtsgrundlage: [wie oben].
- Damit wir Ihnen E-Mails zu Ihrem Konto und zu Datensätzen schicken können: Name und E-Mail-Adresse. Rechtsgrundlage: [wie oben]. E-Mails über geteilte Datensätze, Anfragen um Zugang und fertige Dateien können Sie auf Ihrer Kontoseite abschalten.
- Damit die Eigentümerinnen und Eigentümer von Datensätzen sehen, wer sie geöffnet und heruntergeladen hat: das Zugriffsprotokoll mit Ihrem Namen, der Handlung und der Zeit. Daraus zählen wir auch ohne Namen, wie oft Datensätze genutzt werden. Rechtsgrundlage: [Art. 6 Abs. 1 lit. f DSGVO, unser berechtigtes Interesse zu wissen, wie geschützte Daten genutzt werden / andere].
- Damit das System sicher läuft und nicht missbraucht wird: Ihre Netzwerkadresse (IP-Adresse), die Art des Browsers und die aufgerufenen Seiten. Rechtsgrundlage: [Art. 6 Abs. 1 lit. f DSGVO, unser berechtigtes Interesse an einem sicheren System / andere].
- Damit wir Meldungen zu Fotos nachgehen können: was Sie schreiben, und Ihre E-Mail-Adresse, wenn Sie kein Konto haben und sie für eine Antwort angeben. Rechtsgrundlage: [Art. 6 Abs. 1 lit. f DSGVO, unser berechtigtes Interesse, die Menschen auf Fotos zu schützen / andere].
- Damit wir Forschungsdaten aufbewahren und zeigen können, die personenbezogene Daten enthalten, etwa Namen in einer Tabelle oder Menschen auf einem Foto. Rechtsgrundlage: [nennen, zum Beispiel Art. 6 Abs. 1 lit. e oder f DSGVO zusammen mit dem für Sie geltenden Forschungsrecht].

4. Müssen Sie uns Daten geben?
Öffentliche Datensätze können Sie ohne Konto öffnen. Für ein Konto brauchen wir einen Namen und eine E-Mail-Adresse. Ohne sie können wir Ihnen keines geben.

5. Wer Ihre Daten erhält
- Andere Nutzerinnen und Nutzer: Wer einen Datensatz oder ein Projekt von Ihnen öffnen kann, sieht Ihren Namen. Wenn jemand einen Datensatz oder ein Projekt mit Ihnen teilt, sieht diese Person Ihren Namen und Ihre E-Mail-Adresse. Wenn Sie einen Datensatz mit jemandem teilen, stehen in der E-Mail darüber Ihr Name und Ihre Adresse. Wenn Sie der Person, der ein Datensatz gehört, darüber schreiben oder sie um Zugang bitten, erhält sie beides. Wem ein Datensatz gehört, sieht im Zugriffsprotokoll, wann Sie ihn geöffnet oder heruntergeladen haben.
- Unsere Administratorinnen und Administratoren. Sie können einen privaten Datensatz, der keine Fotosammlung ist, mit einer Begründung für eine Stunde öffnen. Wem er gehört, erfährt das per E-Mail. Aus Fotosammlungen sehen sie einzelne Fotos, die gemeldet wurden, bis über die Meldung entschieden ist, und den Text der Meldung.
- [Die Firma oder Abteilung, die den Server betreibt].
- [Name des E-Mail-Anbieters], der unsere E-Mails zustellt.
- [Name des Anmeldedienstes, etwa unser eigenes Anmeldesystem, Microsoft oder Google], wenn Sie sich mit einem Institutskonto anmelden.
- [Name des KI-Anbieters], wenn jemand einen Entwurf durch KI anfordert: Titel, Beschreibung und Schlagwörter des Datensatzes und Namen aus seiner Datei, etwa die der Spalten. Wer gefragt hat, erfährt der Anbieter nicht. [Diese Zeile löschen, wenn Sie keinen KI-Anbieter oder einen eigenen Server verwenden.]
- [Name des KI-Anbieters], wenn jemand dem Katalog eine Frage stellt: die Frage und das Datum. Wer gefragt hat, erfährt der Anbieter nicht. [Diese Zeile löschen, wenn Sie keinen KI-Anbieter oder einen eigenen Server verwenden.]
- Die OpenStreetMap Foundation, Esri oder OpenTopoMap, nur wenn Sie eine ihrer Karten als Hintergrund einer Karte wählen: Ihr Browser holt sie dann direkt dort. Der Anbieter erfährt, welchen Teil der Welt Sie ansehen, Ihre Netzwerkadresse, die Art und die Sprache des Browsers und die Adresse unseres Systems.
- [Weitere, oder diese Zeile löschen.]
[Wir verkaufen Ihre Daten nicht.]
[Wir übermitteln keine Daten in Länder außerhalb des Europäischen Wirtschaftsraums. / Daten werden nach (Land) übermittelt, weil (Grund). Sie sind geschützt durch (Angemessenheitsbeschluss, Standardvertragsklauseln). Eine Kopie erhalten Sie bei (Adresse).]
Was öffentlich ist, kann jeder Mensch auf der Welt öffnen und sieht dabei auch den Namen der Eigentümerin oder des Eigentümers. Dasselbe gilt für den Namen von Personen, die einen Datensatz von allen finden lassen.
Wenn jemand, der einen Datensatz öffnen kann, einen KI-Assistenten nutzt, erhält dessen Anbieter, was der Assistent liest. Das können auch Ihr Name und personenbezogene Daten in den Dateien sein. Ob Assistenten einen Datensatz lesen dürfen, entscheidet die Person, der er gehört. Öffentliche Datensätze stehen ihnen immer offen.

6. Wie lange wir sie aufbewahren
- Ihr Konto: bis Sie es schließen oder bis [Regel, etwa 12 Monate nach Ihrem Ausscheiden].
- Datensätze und Fotos: bis die Eigentümerin oder der Eigentümer sie löscht[ oder bis (Regel)].
- Was Sie schreiben, wenn Sie um Zugang zu einem Datensatz bitten, und die Antwort: bis der Datensatz gelöscht wird oder Sie Ihr Konto schließen.
- Was Sie schreiben, wenn Sie ein Foto melden: bis die Fotosammlung gelöscht wird. Haben Sie kein Konto und geben eine E-Mail-Adresse an, löschen wir diese, sobald über die Meldung entschieden ist und wir Ihnen das mitgeteilt haben.
- Das Zugriffsprotokoll: [Dauer und Grund. Die Software löscht es nicht von selbst]. Wenn Ihr Konto geschlossen ist, bleiben die meisten Zeilen ohne Ihren Namen stehen. Name und E-Mail-Adresse bleiben in Zeilen über Gruppen, neue Eigentümerinnen und Eigentümer, zurückgehaltene Fotos und Zugriffe der Administration.
- E-Mails, die nicht zugestellt werden konnten, benutzte und abgelaufene Einladungen sowie Anfragen um Zugang, die ohne Antwort endeten: 30 Tage.
- Die Protokolle unserer Server: [Dauer].
- Sicherungskopien: [Dauer]. Bis dahin können sie noch Daten enthalten, die schon gelöscht sind.

7. Cookies
Wir verwenden nur Cookies, die nötig sind, um Sie anzumelden, angemeldet zu halten und Formulare zu schützen. Werbung und Tracking gibt es bei uns nicht.

8. Ihre Rechte
Sie haben, soweit das Gesetz es vorsieht, das Recht auf Auskunft über Ihre Daten und auf eine Kopie, auf Berichtigung, auf Löschung, auf Einschränkung der Verarbeitung und auf Datenübertragbarkeit, also darauf, die Daten, die Sie uns gegeben haben, in einem strukturierten, gängigen und maschinenlesbaren Format zu erhalten.
Wenn wir Daten verarbeiten, weil Sie eingewilligt haben, können Sie die Einwilligung jederzeit widerrufen. Was bis dahin geschah, bleibt rechtmäßig.
Auf Ihrer Kontoseite ändern Sie Ihren Namen und Ihre E-Mail-Adresse, sofern sie nicht aus unserer eigenen Anmeldung stammen, und schließen Ihr Konto. Solange Ihnen noch Datensätze oder Projekte gehören, schreiben Sie uns. Auch für alles andere schreiben Sie uns: [E-Mail-Adresse].
Wenn Sie sich, Ihr Zuhause oder Ihr Fahrzeug auf einem Foto erkennen oder Ihre Daten in einem Datensatz finden, melden Sie das Foto auf seiner Seite oder schreiben Sie uns und nennen Sie die Adresse der Seite.
Sie können sich bei einer Datenschutzbehörde beschweren, zum Beispiel bei der für uns zuständigen: [Name, Adresse, Website].

9. IHR WIDERSPRUCHSRECHT
Verarbeiten wir Ihre Daten für eine Aufgabe im öffentlichen Interesse oder für ein berechtigtes Interesse, können Sie jederzeit widersprechen, aus Gründen, die sich aus Ihrer besonderen Situation ergeben (Art. 21 DSGVO). Schreiben Sie an [E-Mail-Adresse].

10. Automatisierte Entscheidungen
Wir treffen keine Entscheidungen über Sie, die allein auf automatisierter Verarbeitung beruhen, und erstellen keine Profile. Ein Programm sucht in hochgeladenen Fotos nach Gesichtern und Kennzeichen, um sie zu verdecken. Es erkennt nicht, wer jemand ist, und kann einzelne übersehen. Das Foto, wie die Kamera es gemacht hat, bleibt daneben unverändert gespeichert.
```
