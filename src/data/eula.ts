export interface EulaSection {
  title: string;
  body: string;
}

export interface EulaDocument {
  title: string;
  subtitle: string;
  version: string;
  licenseBadge: string;
  sections: EulaSection[];
  acceptLabel: string;
  declineLabel: string;
  scrollHint: string;
}

export const EULA_VERSION = "1.2.4";

export const EULA_CONTENT: Record<"hu" | "en", EulaDocument> = {
  hu: {
    title: "Végfelhasználói Licencszerződés (EULA) és Jogi Nyilatkozat",
    subtitle:
      "Kérjük, a PrimeStation használatának megkezdése előtt olvasd el figyelmesen és fogadd el az alábbi felhasználási feltételeket.",
    version: "PrimeStation v1.2.4 • MIT Szabad Szoftver Licenc",
    licenseBadge: "MIT Open-Source • Garancia nélkül („AS IS”)",
    sections: [
      {
        title: "1. Szoftverlicenc és Nyílt Forráskód (MIT)",
        body: "A PrimeStation ingyenes, nyílt forráskódú szoftver (MIT Licenc). Szabadon használhatod, másolhatod, módosíthatod és továbbterjesztheted, amennyiben az eredeti szerzői jogi megjegyzés és a licencszöveg minden másolatban változatlanul megmarad. A szoftver harmadik féltől származó nyílt forráskódú összetevőket (pl. Tauri, Rust, React, FFmpeg, ViGEmBus, librqbit) is felhasználhat, amelyekre a saját licencfeltételeik irányadók.",
      },
      {
        title: "2. Garancia Kizárása („AS IS” — ABSOLUTELY NO WARRANTY)",
        body: "A szoftvert „JELEN ÁLLAPOTÁBAN” („AS IS”) bocsátjuk rendelkezésre, MINDENFÉLE KIFEJEZETT VAGY HALLGATÓLAGOS GARANCIA NÉLKÜL — ideértve, de nem kizárólagosan az értékesíthetőségre, az adott célra való alkalmasságra, a hibamentes vagy megszakítás nélküli működésre és a jogsértés-mentességre vonatkozó garanciákat. A szoftver használatával kapcsolatos teljes kockázatot kizárólag a felhasználó viseli.",
      },
      {
        title: "3. Felelősség Teljes Kizárása (Limitation of Liability)",
        body: "A szerző, a fejlesztők és a közreműködők semmilyen körülmények között nem vállalnak felelősséget semmilyen közvetlen, közvetett, véletlenszerű, különleges vagy következményi kárért — ideértve az adatvesztést, játékmentések sérülését, rendszer- vagy hardverhibát, bevételkiesést, hálózati problémát vagy harmadik fél szoftvereivel való összeférhetetlenséget —, amely a PrimeStation használatából vagy használhatatlanságából ered, még akkor sem, ha az ilyen károk lehetőségére előzetesen felhívták a figyelmüket.",
      },
      {
        title: "4. Felhasználói Felelősség és Jogszabályi Megfelelés",
        body: "A felhasználó teljes és kizárólagos felelősséggel tartozik minden általa elindított játékért, fájlműveletért, hálózati megosztásért (Save Vault, Web Companion, távoli közvetítés) és letöltésért. A PrimeStation kizárólag egy helyi PC-s felület; a felhasználó köteles betartani a lakóhelye szerinti hatályos szerzői jogi és egyéb jogszabályokat.",
      },
      {
        title: "5. Anonim Használati és Hardver Statisztika",
        body: "A PrimeStation alapértelmezés szerint anonim, névtelen használati és hardver-összegző statisztikát küld (egyedi véletlen telepítési azonosító, szoftververzió, CPU/GPU/RAM/kijelző típus, aktív funkciók). Személyes fájlokat, jelszavakat, játékcímeket vagy felhasználói fiókadatokat NEM gyűjtünk. Ez a használati statisztika nagyban segíti a fejlesztői munkát, a hibajavítást és a különböző hardverekre való optimalizálást. Amennyiben ezt nem szeretnéd engedélyezni, bármikor egyetlen kattintással kikapcsolhatod a Beállítások → Rendszer / Hibakeresés menüpontban.",
      },
      {
        title: "6. A Szerződés Elfogadása",
        body: "Az „Elfogadom és folytatom” gomb megnyomásával vagy a PrimeStation használatával kijelented, hogy elolvastad, megértetted és magadra nézve kötelezőnek fogadod el jelen licencszerződés és felelősségkizárás minden pontját.",
      },
    ],
    acceptLabel: "Elfogadom a feltételeket és folytatom",
    declineLabel: "Elutasítás és kilépés",
    scrollHint: "Görgess a jobb karral, nyilakkal vagy egérrel a teljes szöveghez",
  },
  en: {
    title: "End-User License Agreement (EULA) & Legal Notice",
    subtitle:
      "Please review and accept the following terms and license notice carefully before using PrimeStation.",
    version: "PrimeStation v1.2.4 • MIT Open-Source License",
    licenseBadge: "MIT Open-Source • Provided AS IS (No Warranty)",
    sections: [
      {
        title: "1. Open-Source License (MIT)",
        body: "PrimeStation is free, open-source software released under the MIT License. You may freely use, copy, modify, and redistribute this software provided that the original copyright notice and license text are preserved in all copies. PrimeStation also integrates third-party open-source components (such as Tauri, Rust, React, FFmpeg, ViGEmBus, and librqbit), each governed by its own respective license.",
      },
      {
        title: "2. Disclaimer of Warranty (ABSOLUTELY NO WARRANTY)",
        body: "THIS SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE, UNINTERRUPTED OPERATION, AND NONINFRINGEMENT. THE ENTIRE RISK AS TO THE QUALITY, STABILITY, AND PERFORMANCE OF THE SOFTWARE RESTS SOLELY WITH YOU.",
      },
      {
        title: "3. Complete Limitation of Liability",
        body: "IN NO EVENT SHALL THE AUTHOR, DEVELOPERS, OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES — INCLUDING DATA LOSS, CORRUPTED GAME SAVES, SYSTEM OR HARDWARE ISSUES, NETWORK INTERRUPTIONS, OR THIRD-PARTY SOFTWARE CONFLICTS — ARISING IN ANY WAY OUT OF THE USE OR INABILITY TO USE PRIMESTATION, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGES.",
      },
      {
        title: "4. User Responsibility & Legal Compliance",
        body: "You are solely and exclusively responsible for all games, files, backups, network shares (Save Vault, Web Companion, remote streaming), and downloads initiated through your system. PrimeStation is strictly a local PC interface; you agree to comply with all applicable local laws and third-party terms of service.",
      },
      {
        title: "5. Anonymous Usage & Hardware Statistics",
        body: "By default, PrimeStation sends anonymous, deduplicated usage and hardware summary statistics (a random installation UUID, app version, CPU/GPU/RAM/display specs, and enabled feature flags). No personal files, passwords, account credentials, or game library titles are collected. This usage telemetry greatly helps ongoing development, bug fixing, and hardware optimization. If you prefer not to share anonymous statistics, you can opt out at any time under Settings → System / Diagnostics.",
      },
      {
        title: "6. Acceptance of Terms",
        body: "By clicking \"Accept & Continue\" or using PrimeStation, you acknowledge that you have read, understood, and agree to be bound by all terms, warranty disclaimers, and limitations of liability stated above.",
      },
    ],
    acceptLabel: "Accept Terms & Continue",
    declineLabel: "Decline & Exit",
    scrollHint: "Scroll with Right Stick, arrows, or mouse wheel to read all terms",
  },
};
