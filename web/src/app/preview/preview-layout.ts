import { Component } from '@angular/core';
import { RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';
import { BrandLogo } from '../brand/brand-logo';

/** Frame of the client preview (WEB-00): public, no login, so it wears the store brand. */
@Component({
  selector: 'app-preview-layout',
  imports: [RouterOutlet, RouterLink, RouterLinkActive, BrandLogo],
  host: { class: 'brand-store' },
  styleUrl: './preview-layout.css',
  templateUrl: './preview-layout.html',
})
export class PreviewLayout {}
