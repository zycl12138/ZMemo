import { mount } from 'svelte';
import './pet.css';
import DesktopPetApp from './DesktopPetApp.svelte';

const target = document.getElementById('app');
if (target) {
  mount(DesktopPetApp, { target });
}
