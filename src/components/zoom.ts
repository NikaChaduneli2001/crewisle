/** How much larger everything is drawn on a big screen. See `--zoom` in `styles.css`. */
export const zoom = () => Number(getComputedStyle(document.documentElement).getPropertyValue("--zoom")) || 1;
