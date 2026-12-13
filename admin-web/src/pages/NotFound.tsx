import { PageHead } from '../components/ui';
import { t } from '../i18n';
import { Link } from '../lib/router';

export function NotFound() {
  return (
    <>
      <PageHead title={t.notFound.title} sub={t.notFound.text} />
      <div>
        <Link to="/" className="btn">
          {t.notFound.back}
        </Link>
      </div>
    </>
  );
}
