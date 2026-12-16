import { mount } from 'svelte';
import { installFrontendDiagnostics } from '../../lib/ipc';
import './pet.css';
import DesktopPetApp from './DesktopPetApp.svelte';

installFrontendDiagnostics('pet');

const target = document.getElementById('app');
if (target) {
  mount(DesktopPetApp, { target });
}
