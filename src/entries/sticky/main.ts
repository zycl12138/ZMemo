import { mount } from 'svelte';
import '../../lib/skins/skins.css';
import StickyApp from './StickyApp.svelte';

const target = document.getElementById('app');
if (target) {
  mount(StickyApp, { target });
}
