import { mount } from 'svelte';
import '../../lib/skins/skins.css';
import DrawerApp from './DrawerApp.svelte';

const target = document.getElementById('app');
if (target) {
  mount(DrawerApp, { target });
}
