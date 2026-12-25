// The picker reads the same catalog.json as the app, so new wallpapers appear here too.
const still = document.getElementById('still');
const live = document.getElementById('live');
const motion = document.getElementById('motion');
const thumbs = document.getElementById('thumbs');
const about = document.getElementById('about');
let playing = !matchMedia('(prefers-reduced-motion: reduce)').matches && !navigator.connection?.saveData;
let current;

// Release assets and other sites are left to the app; the page only plays files next to it.
const local = (path) => typeof path === 'string' && !/^[a-z][a-z0-9+.-]*:|^\/\//i.test(path);

function sync() {
  motion.hidden = !current;
  motion.textContent = playing ? 'Pause' : 'Play';
  if (!current) return;
  if (!playing) return live.pause();
  const small = matchMedia('(max-width: 760px)').matches;
  const file = [small ? current.preview_url : current.video_url, current.preview_url, current.video_url].find(local);
  if (!file) return;
  if (live.getAttribute('src') !== file) live.src = file;
  live.play().catch((error) => {
    // A newer choice interrupts the previous one; only a real refusal stops playback.
    if (error.name === 'NotAllowedError') { playing = false; motion.textContent = 'Play'; }
  });
}

function wear(wallpaper) {
  current = wallpaper;
  live.classList.remove('on');
  live.removeAttribute('src');
  live.load();
  still.src = wallpaper.thumbnail_url;
  about.textContent = wallpaper.description ?? '';
  for (const button of thumbs.children) button.setAttribute('aria-pressed', button.dataset.id === wallpaper.id);
  sync();
}

live.addEventListener('playing', () => live.classList.add('on'));
motion.addEventListener('click', () => { playing = !playing; sync(); });
new IntersectionObserver(([hero]) => {
  if (!current || !playing) return;
  if (hero.isIntersecting) live.play().catch(() => {}); else live.pause();
}).observe(document.querySelector('.hero'));

fetch('catalog.json')
  .then((response) => { if (!response.ok) throw new Error(response.status); return response.json(); })
  .then(({ wallpapers }) => {
    const shown = wallpapers.filter((w) => local(w.thumbnail_url)).slice(0, 6);
    for (const w of shown) {
      const button = document.createElement('button');
      button.type = 'button';
      button.dataset.id = w.id;
      const image = new Image();
      image.src = w.thumbnail_url;
      image.alt = '';
      const name = document.createElement('span');
      name.textContent = w.title;
      button.append(image, name);
      button.addEventListener('click', () => wear(w));
      thumbs.append(button);
    }
    if (shown.length) wear(shown[0]);
  })
  .catch(() => { document.querySelector('.picker').hidden = true; });
