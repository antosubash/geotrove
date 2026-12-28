/**
 * Finds texts of the pages that nobody can translate, or that `lang/` does not translate yet. The same for the texts of
 * the server is in `app/tests/translations.rs`.
 */
import { readdirSync, readFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import ts from 'typescript';
import { describe, expect, it } from 'vite-plus/test';

/** Files that are not translated yet. A new file never goes here. */
const WAITING: string[] = [
    'components/AssistantAccess.tsx',
    'components/CatalogMap.tsx',
    'components/ContactOwner.tsx',
    'components/CopyField.tsx',
    'components/CopyLink.tsx',
    'components/CoveringProgress.tsx',
    'components/DatasetFile.tsx',
    'components/DatasetMap.tsx',
    'components/DeletePhoto.tsx',
    'components/Favourite.tsx',
    'components/FileFacts.tsx',
    'components/GiveUpUpload.tsx',
    'components/Institute.tsx',
    'components/KeepOriginals.tsx',
    'components/LayerStyleFields.tsx',
    'components/LicenceField.tsx',
    'components/MapLegend.tsx',
    'components/MarkPlaces.tsx',
    'components/NeedsTwoStep.tsx',
    'components/Openness.tsx',
    'components/PhotoCheck.tsx',
    'components/PhotoLicence.tsx',
    'components/PhotoLists.tsx',
    'components/PhotoMap.tsx',
    'components/PhotosInView.tsx',
    'components/Plain.tsx',
    'components/ProjectMembers.tsx',
    'components/ProjectSettings.tsx',
    'components/Recipient.tsx',
    'components/ReleaseVersion.tsx',
    'components/Sharing.tsx',
    'components/StyleRows.tsx',
    'components/UnfinishedUploads.tsx',
    'components/UploadForm.tsx',
    'components/Versions.tsx',
    'components/WhatOpens.tsx',
    'components/WithdrawOrDelete.tsx',
    'components/Withdrawn.tsx',
    'layouts/AdminLayout.tsx',
    'pages/Error.tsx',
    'pages/Welcome.tsx',
    'pages/account.tsx',
    'pages/admin/accounts.tsx',
    'pages/admin/conversions.tsx',
    'pages/admin/datasets.tsx',
    'pages/admin/groups/index.tsx',
    'pages/admin/groups/show.tsx',
    'pages/admin/index.tsx',
    'pages/admin/settings.tsx',
    'pages/admin/storage.tsx',
    'pages/auth/ConfirmPassword.tsx',
    'pages/auth/ForgotPassword.tsx',
    'pages/auth/Login.tsx',
    'pages/auth/Register.tsx',
    'pages/auth/ResetPassword.tsx',
    'pages/auth/TwoStepChallenge.tsx',
    'pages/auth/VerifyEmail.tsx',
    'pages/catalog.tsx',
    'pages/datasets/check.tsx',
    'pages/datasets/collection.tsx',
    'pages/datasets/create.tsx',
    'pages/datasets/edit.tsx',
    'pages/datasets/index.tsx',
    'pages/datasets/log.tsx',
    'pages/datasets/project.tsx',
    'pages/datasets/rows.tsx',
    'pages/datasets/show.tsx',
    'pages/datasets/style.tsx',
    'pages/help.tsx',
    'pages/imports/zenodo.tsx',
    'pages/invitations/show.tsx',
    'pages/privacy.tsx',
    'pages/projects/index.tsx',
    'pages/projects/show.tsx',
    'pages/proposals/index.tsx',
    'pages/proposals/show.tsx',
    'pages/tokens.tsx',
    'pages/two-step.tsx',
];

/** Names that read the same in every language. */
const NAMES = new Set(['Geotrove', 'English', 'Deutsch']);

/** Properties whose value a person reads. */
const READ = new Set(['alt', 'aria-label', 'badge', 'description', 'heading', 'label', 'placeholder', 'text', 'title']);

const root = join(import.meta.dirname, '..');
const german = JSON.parse(readFileSync(join(root, '../../lang/de.json'), 'utf8')) as Record<
    string,
    string | Record<string, string>
>;

function problems(path: string, code: string) {
    const found: string[] = [];
    const file = ts.createSourceFile(path, code, ts.ScriptTarget.Latest, true);

    function plain(text: string) {
        const words = text.replace(/&\w+;/g, ' ').trim();
        if (/\p{L}{2}/u.test(words) && !NAMES.has(words)) {
            found.push(`not translatable: ${words}`);
        }
    }

    /** What a person would read of an expression. What a function returns is that function's business. */
    function shown(node: ts.Expression) {
        if (ts.isStringLiteralLike(node)) {
            plain(node.text);
        } else if (ts.isTemplateExpression(node)) {
            plain([node.head.text, ...node.templateSpans.map((span) => span.literal.text)].join(' '));
        } else if (ts.isConditionalExpression(node)) {
            shown(node.whenTrue);
            shown(node.whenFalse);
        } else if (ts.isBinaryExpression(node)) {
            const operator = node.operatorToken.kind;
            if (operator !== ts.SyntaxKind.AmpersandAmpersandToken) {
                shown(node.left);
            }
            shown(node.right);
        } else if (ts.isParenthesizedExpression(node)) {
            shown(node.expression);
        }
    }

    function key(node: ts.Expression | undefined) {
        if (node && ts.isStringLiteralLike(node) && !german[node.text]) {
            found.push(`no German text: ${node.text}`);
        }
    }

    function visit(node: ts.Node) {
        if (ts.isJsxText(node)) {
            plain(node.text);
        } else if (ts.isJsxExpression(node) && node.expression) {
            const holder = node.parent;
            if (!ts.isJsxAttribute(holder) || READ.has(holder.name.getText(file))) {
                shown(node.expression);
            }
        } else if (ts.isJsxAttribute(node) && node.initializer && ts.isStringLiteral(node.initializer)) {
            if (READ.has(node.name.getText(file))) {
                plain(node.initializer.text);
            }
        } else if (ts.isCallExpression(node) && ts.isIdentifier(node.expression)) {
            const name = node.expression.text;
            if (name === 't' || name === 'msg' || name === 'rich') {
                key(node.arguments[0]);
            } else if (name === 'tc') {
                key(node.arguments[2]);
            }
        }
        ts.forEachChild(node, visit);
    }
    visit(file);

    return found;
}

const files = readdirSync(root, { recursive: true, encoding: 'utf8' })
    .filter((path) => /\.tsx?$/.test(path) && !/\.(test|d)\.tsx?$/.test(path))
    .map((path) => join(root, path));

describe('translations', () => {
    it('cover every text of the pages, apart from the files that wait', () => {
        const found = files.flatMap((path) => {
            const name = relative(root, path).replaceAll('\\', '/');
            const wrong = problems(path, readFileSync(path, 'utf8'));
            if (WAITING.includes(name)) {
                // A file that is done comes off the list, so that it stays done.
                return wrong.length > 0 ? [] : [`${name}: take it off the list of waiting files`];
            }

            return wrong.map((problem) => `${name}: ${problem}`);
        });

        expect(found).toEqual([]);
    });

    it('notice a new text that is not translated', () => {
        const code = `const page = <Card title="Snow"><p>Depth of {on ? 'the snow' : t('Nowhere in the file')}</p></Card>;`;

        expect(problems('page.tsx', code)).toEqual([
            'not translatable: Snow',
            'not translatable: Depth of',
            'not translatable: the snow',
            'no German text: Nowhere in the file',
        ]);
    });

    it('keep the placeholders of each text', () => {
        const names = (text: string) => [...new Set(text.match(/:[a-z_]+/gi))].sort().join(' ').toLowerCase();
        const wrong = Object.entries(german).filter(([english, translated]) =>
            typeof translated === 'string'
                ? names(english) !== names(translated)
                : !translated.other || Object.values(translated).some((form) => !form),
        );

        expect(wrong).toEqual([]);
    });
});
