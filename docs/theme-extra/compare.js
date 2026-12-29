// Adds the slider to every before and after comparison, see compare.css.
for (const compare of document.querySelectorAll('.compare')) {
    const slider = Object.assign(document.createElement('input'), { type: 'range', step: 'any', autocomplete: 'off' });
    slider.setAttribute('aria-label', `Compare ${compare.dataset.before} with ${compare.dataset.after}`);
    slider.addEventListener('input', () => compare.style.setProperty('--split', `${slider.value}%`));
    const handle = document.createElement('span');
    handle.className = 'handle';
    compare.append(slider, handle);
}
