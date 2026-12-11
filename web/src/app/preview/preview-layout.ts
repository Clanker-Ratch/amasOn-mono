import { Component } from '@angular/core';
import { RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';

/** Frame of the client preview (WEB-00): public, no login. */
@Component({
  selector: 'app-preview-layout',
  imports: [RouterOutlet, RouterLink, RouterLinkActive],
  styleUrl: './preview-layout.css',
  templateUrl: './preview-layout.html',
})
export class PreviewLayout {}
