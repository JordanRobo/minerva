// The appearance choice, stored on this device: 'system' follows the OS,
// 'light'/'dark' pin it. The pre-paint script in app.html mirrors this logic
// before hydration; keep the two in sync.
export type ThemeMode = 'system' | 'light' | 'dark';

export function getTheme(): ThemeMode {
	const v = localStorage.getItem('minerva-theme');
	return v === 'light' || v === 'dark' ? v : 'system';
}

export function setTheme(mode: ThemeMode): void {
	localStorage.setItem('minerva-theme', mode);
	const dark =
		mode === 'dark' || (mode === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);
	document.documentElement.classList.toggle('dark', dark);
	document.querySelector('meta[name="color-scheme"]')!.setAttribute('content', mode === 'system' ? 'light dark' : mode);
}
