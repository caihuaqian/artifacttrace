from pathlib import Path
from playwright.sync_api import sync_playwright
import os
import json


def parse_bool(value: str, default: bool) -> bool:
    if value is None:
        return default
    return value.strip().lower() == 'true'


def build_output_paths(output_dir: str, output_basename: str):
    base_dir = Path(output_dir)
    base_dir.mkdir(parents=True, exist_ok=True)
    return {
        'screenshot': base_dir / f'{output_basename}.png',
        'html': base_dir / f'{output_basename}.html',
        'ax_snapshot': base_dir / f'{output_basename}.accessibility.json',
    }


def pick_page(pages, target_hint: str):
    page = pages[0]
    matched = []
    if target_hint:
        for candidate in pages:
            title = ''
            url = ''
            try:
                title = candidate.title()
            except Exception:
                pass
            try:
                url = candidate.url
            except Exception:
                pass
            if target_hint in title or target_hint in url:
                matched.append({
                    'page': candidate,
                    'title': title,
                    'url': url,
                })
        if matched:
            page = matched[0]['page']
    return page, matched


def main():
    cdp_port = os.environ.get('CDP_PORT', '9222')
    target_hint = os.environ.get('TARGET_HINT', '')
    output_dir = os.environ.get('OUTPUT_DIR', 'outputs/evidence')
    output_basename = os.environ.get('OUTPUT_BASENAME', 'cdp-page-capture')
    full_page = parse_bool(os.environ.get('FULL_PAGE'), True)

    outputs = build_output_paths(output_dir, output_basename)

    with sync_playwright() as p:
        browser = p.chromium.connect_over_cdp(f'http://127.0.0.1:{cdp_port}')
        pages = []
        for context in browser.contexts:
            pages.extend(context.pages)

        if not pages:
            raise RuntimeError('未发现任何已打开页面')

        page, matched = pick_page(pages, target_hint)
        page.bring_to_front()

        page.screenshot(path=str(outputs['screenshot']), full_page=full_page)
        outputs['html'].write_text(page.content(), encoding='utf-8')

        ax_snapshot = page.accessibility.snapshot()
        outputs['ax_snapshot'].write_text(
            json.dumps(ax_snapshot, ensure_ascii=False, indent=2),
            encoding='utf-8'
        )

        result = {
            'ok': True,
            'cdpPort': cdp_port,
            'title': page.title(),
            'url': page.url,
            'outputs': {
                'screenshot': str(outputs['screenshot']),
                'html': str(outputs['html']),
                'accessibilitySnapshot': str(outputs['ax_snapshot']),
            },
            'matchedCandidates': [
                {'title': item['title'], 'url': item['url']} for item in matched
            ] if target_hint else []
        }
        print(json.dumps(result, ensure_ascii=False, indent=2))
        browser.close()


if __name__ == '__main__':
    main()
