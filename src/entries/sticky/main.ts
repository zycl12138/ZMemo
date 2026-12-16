import { mount } from 'svelte';
import { installFrontendDiagnostics } from '../../lib/ipc';
import '../../lib/skins/skins.css';
import StickyApp from './StickyApp.svelte';

installFrontendDiagnostics('sticky');

const target = document.getElementById('app');
if (target) {
  mount(StickyApp, { target });
}
