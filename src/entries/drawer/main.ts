import { mount } from 'svelte';
import { installFrontendDiagnostics } from '../../lib/ipc';
import '../../lib/skins/skins.css';
import DrawerApp from './DrawerApp.svelte';

installFrontendDiagnostics('drawer');

const target = document.getElementById('app');
if (target) {
  mount(DrawerApp, { target });
}
