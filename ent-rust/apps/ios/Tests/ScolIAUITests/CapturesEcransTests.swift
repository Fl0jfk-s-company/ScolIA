#if os(iOS)
import SwiftUI
import UIKit
import XCTest
import ScolIACore
@testable import ScolIAUI

/// Captures d'écran des écrans principaux de l'appli iOS (simulateur, aucun réseau).
///
/// Ce n'est PAS un test de non-régression visuelle : les PNG sont publiés en artefact de CI (`captures-ios`) pour être
/// relus à l'œil, parce qu'aucun écran mobile n'a encore été vu sur un appareil. Les réponses du « serveur » sont les
/// fixtures dorées du contrat mobile (`ent-rust/contrat/mobile`) : mêmes formes JSON que la vraie API, données fictives.
///
/// Cible compilée seulement avec `SCOLIA_CAPTURES=1` (voir `Package.swift`). Miroir de `CapturesEcransTest.kt` (Android).

/// Serveur factice : rejoue les fixtures par « MÉTHODE /chemin » (segments `{x}` joker).
private final class ServeurFixtures: Transport, @unchecked Sendable {
    private let verrou = NSLock()
    private var routes: [(NSRegularExpression, Data)] = []
    private(set) var absentes = Set<String>()
    private(set) var dernierAppel = Date()

    private let panne: Bool

    init(dossier: URL, donnees: [URL] = [], panne: Bool = false) {
        self.panne = panne
        var vues = Set<String>()
        // Réponses propres aux essais (écrans sans fixture de contrat) : elles passent avant les fixtures dorées.
        for (route, json) in ReponsesEssais.toutes {
            if let re = try? NSRegularExpression(pattern: "^" + Self.motif(route) + "$") { routes.append((re, Data(json.utf8))) }
            vues.insert(route)
        }
        // Les données d'essai des captures passent avant les fixtures dorées : la première route vue gagne.
        let fichiers = (donnees + [dossier]).flatMap { d in
            (FileManager.default.enumerator(at: d, includingPropertiesForKeys: nil)?.allObjects as? [URL] ?? [])
                .filter { $0.pathExtension == "json" }
                .sorted { $0.path < $1.path }
        }
        for f in fichiers {
            guard let data = try? Data(contentsOf: f),
                  let o = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
                  let route = o["route"] as? String, let statut = o["statut"] as? Int, (200..<300).contains(statut),
                  let corps = o["corps"], !vues.contains(route),
                  // La fixture de `/portail/session` montre un ENT pas encore ouvert : elle masquerait les écrans.
                  route != "GET /portail/session",
                  let json = try? JSONSerialization.data(withJSONObject: corps, options: [.fragmentsAllowed])
            else { continue }
            vues.insert(route)
            if let re = try? NSRegularExpression(pattern: "^" + Self.motif(route) + "$") { routes.append((re, json)) }
        }
    }

    private static func motif(_ route: String) -> String {
        route.split(separator: "/", omittingEmptySubsequences: false)
            .map { $0.hasPrefix("{") ? "[^/]+" : NSRegularExpression.escapedPattern(for: String($0)) }
            .joined(separator: "/")
    }

    func executer(_ requete: RequeteHttp) async throws -> ReponseHttp {
        let cle = "\(requete.methode) \(requete.url.path)"
        verrou.lock(); defer { verrou.unlock() }
        dernierAppel = Date()
        // État d'erreur : toutes les lectures échouent, sauf de quoi entrer dans l'écran (identité, droits, enfants).
        if panne, requete.methode == "GET", !["/auth/", "/roles/"].contains(where: { requete.url.path.hasPrefix($0) }), requete.url.path != "/famille/enfants" {
            let corps = #"{"erreur":{"code":"service.indisponible","message":"Service momentanément indisponible. Réessayez dans quelques minutes.","champs":[],"trace":"essai"}}"#
            return ReponseHttp(statut: 503, corps: Data(corps.utf8))
        }
        let plage = NSRange(cle.startIndex..., in: cle)
        if let (_, corps) = routes.first(where: { $0.0.firstMatch(in: cle, range: plage) != nil }) {
            return ReponseHttp(statut: 200, corps: corps)
        }
        absentes.insert(cle)
        return ReponseHttp(statut: 404, corps: Data(#"{"error":"fixture absente"}"#.utf8))
    }

    func silenceDepuis() -> TimeInterval {
        verrou.lock(); defer { verrou.unlock() }
        return Date().timeIntervalSince(dernierAppel)
    }

    func routesAbsentes() -> [String] {
        verrou.lock(); defer { verrou.unlock() }
        return absentes.sorted()
    }
}

private struct Persona {
    let nom: String
    let role: String
    let droits: [Droit]
    var eleveId: String? = nil
}

@MainActor
final class CapturesEcransTests: XCTestCase {
    private let base = URL(string: "https://lpnb.scolia.fr")!
    private var rattachement: Rattachement { Rattachement(baseURL: base, slug: "lpnb", nom: "Lycée Pierre Nord") }

    private static let personas: [Persona] = [
        Persona(nom: "prof", role: "prof", droits: [
            Droit(action: "absences.lire", portee: "mes_classes"), Droit(action: "appel.faire", portee: "mes_classes"),
            Droit(action: "notes.saisir", portee: "mes_classes"), Droit(action: "cahier.ecrire", portee: "mes_classes"),
            Droit(action: "discipline.observer", portee: "mes_classes"), Droit(action: "eleves.annuaire", portee: "mes_classes"),
        ]),
        Persona(nom: "vie_scolaire", role: "cpe", droits: [
            Droit(action: "appel.verifier", portee: "etablissement"), Droit(action: "absences.lire", portee: "etablissement"),
            Droit(action: "assiduite.suivre", portee: "etablissement"), Droit(action: "assiduite.signaler", portee: "etablissement"),
            Droit(action: "eleves.annuaire", portee: "etablissement"), Droit(action: "absences.justifier", portee: "etablissement"),
        ]),
        Persona(nom: "direction", role: "direction", droits: [
            Droit(action: "appel.verifier", portee: "etablissement"), Droit(action: "absences.lire", portee: "etablissement"),
            Droit(action: "assiduite.suivre", portee: "etablissement"), Droit(action: "eleves.annuaire", portee: "etablissement"),
            Droit(action: "personnels.annuaire", portee: "etablissement"), Droit(action: "voyages.annuaire", portee: "etablissement"),
            Droit(action: "paie.arreter", portee: "etablissement"), Droit(action: "achats.receptionner", portee: "etablissement"),
            Droit(action: "violations.declarer", portee: "etablissement"),
        ]),
        Persona(nom: "parent", role: "parent", droits: []),
        Persona(nom: "eleve", role: "eleve", droits: [], eleveId: "00000000-0000-4000-8000-000000000003"),
    ]

    private var sortie: URL {
        let d = ProcessInfo.processInfo.environment["SCOLIA_CAPTURES_SORTIE"].flatMap { $0.isEmpty ? nil : $0 }
            ?? (NSTemporaryDirectory() + "captures-ecrans")
        let u = URL(fileURLWithPath: d, isDirectory: true)
        try? FileManager.default.createDirectory(at: u, withIntermediateDirectories: true)
        return u
    }

    /// `SCOLIA_CONTRAT` sinon `ent-rust/contrat/mobile` (Tests/ScolIAUITests → ent-rust : 4 niveaux au-dessus du dossier).
    private var dossierContrat: URL {
        if let d = ProcessInfo.processInfo.environment["SCOLIA_CONTRAT"], !d.isEmpty { return URL(fileURLWithPath: d) }
        var u = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { u.deleteLastPathComponent() }
        return u.appendingPathComponent("contrat/mobile")
    }

    private func me(_ p: Persona, portee: String = "complete") -> Me {
        Me(userId: "00000000-0000-4000-8000-000000000002", email: "persona@ent.test",
           etablissementId: "00000000-0000-4000-8000-000000000001", role: p.role, eleveId: p.eleveId,
           passkeyCount: 1, portee: portee, assurance: "passkey", client: "mobile", passkeyObligatoire: false)
    }

    private func brancher(_ api: ServeurFixtures, etat: (Me?) -> EtatConnexion, persona: Persona?, verrouille: Bool = false) -> AppModele {
        let client = ApiClient(baseURL: base, transport: api, jeton: { "jeton-test" })
        let lecteur = LecteurHorsLigne(client: client, cache: CacheMemoire(), prefixe: { "test" })
        let modele = AppModele()
        modele.brancherPourCaptures(rattachement, client: client, lecteur: lecteur, etat: etat(persona.map { me($0) }), verrouille: verrouille)
        return modele
    }

    /// Héberge la vue dans une fenêtre de la taille d'un iPhone 15, laisse arriver les réponses puis écrit un PNG.
    private func capturer<V: View>(_ vue: V, nom: String, api: ServeurFixtures? = nil) throws {
        let taille = CGSize(width: 393, height: 852)
        let fenetre = UIWindow(frame: CGRect(origin: .zero, size: taille))
        fenetre.rootViewController = UIHostingController(rootView: vue)
        fenetre.makeKeyAndVisible()
        let debut = Date()
        repeat {
            RunLoop.main.run(until: Date().addingTimeInterval(0.1))
        } while Date().timeIntervalSince(debut) < 0.5 || ((api?.silenceDepuis() ?? 1) < 0.4 && Date().timeIntervalSince(debut) < 5)
        // Sans application hôte, la fenêtre n'a pas de scène : `drawHierarchy` rend alors une image entièrement vide.
        // Le rendu de la couche dessine l'écran (sans les effets de flou).
        fenetre.layoutIfNeeded()
        let image = UIGraphicsImageRenderer(bounds: fenetre.bounds).image { contexte in
            UIColor.systemBackground.setFill()
            contexte.fill(fenetre.bounds)
            fenetre.layer.render(in: contexte.cgContext)
        }
        let png = try XCTUnwrap(image.pngData(), "PNG vide pour \(nom)")
        try png.write(to: sortie.appendingPathComponent("\(nom).png"))
        let piece = XCTAttachment(image: image)
        piece.name = nom
        piece.lifetime = .keepAlways
        add(piece)
        fenetre.isHidden = true
    }

    func test_avant_connexion() throws {
        let modele = AppModele()
        try capturer(EcranRattachement(modele: modele), nom: "00_rattachement")
    }

    func test_connexion_et_verrou() throws {
        let api = ServeurFixtures(dossier: dossierContrat)
        try capturer(EcranConnexion(modele: brancher(api, etat: { _ in .deconnecte }, persona: nil)), nom: "01_connexion")
        let p = Self.personas[0]
        let m = brancher(api, etat: { Self.etat($0!, p.droits) }, persona: p, verrouille: true)
        try capturer(EcranVerrou(modele: m), nom: "03_verrou")
    }

    private static func etat(_ me: Me, _ droits: [Droit]) -> EtatConnexion { .connecte(me, Capacites.espace(me: me, droits: droits)) }

    /// Persona d'essai : ouvre les écrans récents (visio, accidents, familles à prévenir, message à tous, assistant, plan de classe).
    private static let essais = Persona(nom: "essais", role: "prof", droits: [
        "appel.faire", "cahier.ecrire", "notes.saisir", "eleves.annuaire", "sante.registre.saisir", "sante.premiers_secours",
        "notifications.avis_voir", "notifications.diffuser", "notifications.diffusion.valider", "ia.utiliser",
    ].map { Droit(action: $0, portee: "etablissement") })

    // Écrans du quotidien : textes longs et état d'erreur (miroir d'Android).
    func test_quotidien_long_du_professeur() throws { try quotidien(Self.personas[0], "long", panne: false) }
    func test_quotidien_long_de_la_famille() throws { try quotidien(Self.personas[3], "long", panne: false) }
    func test_quotidien_long_de_l_eleve() throws { try quotidien(Self.personas[4], "long", panne: false) }
    func test_quotidien_erreur_du_professeur() throws { try quotidien(Self.personas[0], "erreur", panne: true) }
    func test_quotidien_erreur_de_la_famille() throws { try quotidien(Self.personas[3], "erreur", panne: true) }
    func test_quotidien_erreur_de_l_eleve() throws { try quotidien(Self.personas[4], "erreur", panne: true) }

    private static let ecransQuotidiens = Set(["aFaire", "appel", "messagerie", "notes", "cantine", "repas", "porte_monnaie",
                                              "factures", "absences", "mesAbsences", "cdi"])

    private func quotidien(_ p: Persona, _ variante: String, panne: Bool) throws {
        try parcourir(p, prefixe: "\(variante)__\(p.nom)", variante: variante, panne: panne, seulement: Self.ecransQuotidiens)
    }

    /// Données d'essai partagées avec Android (`ent-rust/apps/captures`, voir `generer.py`).
    private func donnees(_ variante: String) -> URL {
        dossierContrat.appendingPathComponent("../../apps/captures/\(variante)").standardized
    }

    func test_ecrans_recents() throws { try parcourir(Self.essais) }
    func test_ecrans_du_professeur() throws { try parcourir(Self.personas[0]) }
    func test_ecrans_de_la_vie_scolaire() throws { try parcourir(Self.personas[1]) }
    func test_ecrans_de_la_direction() throws { try parcourir(Self.personas[2]) }
    func test_ecrans_de_la_famille() throws { try parcourir(Self.personas[3]) }
    func test_ecrans_de_l_eleve() throws { try parcourir(Self.personas[4]) }

    /// Un persona : la coquille (barre d'onglets), puis chaque module que ses droits ouvrent, un par un.
    private func parcourir(_ p: Persona, prefixe: String? = nil, variante: String = "base", panne: Bool = false,
                           seulement: Set<String>? = nil) throws {
        let prefixe = prefixe ?? p.nom
        let api = ServeurFixtures(dossier: dossierContrat, donnees: [donnees(variante), donnees("base")], panne: panne)
        let moi = me(p)
        let espace = Capacites.espace(me: moi, droits: p.droits)
        let modele = brancher(api, etat: { Self.etat($0!, p.droits) }, persona: p)
        var echecs: [String] = []
        if seulement == nil {
            do { try capturer(Coquille(modele: modele, me: moi, espace: espace), nom: "\(prefixe)__COQUILLE", api: api) } catch { echecs.append("coquille : \(error)") }
        }
        for m in espace.modules where seulement?.contains(m.id) ?? true {
            do {
                try capturer(
                    NavigationStack {
                        EcranModule(module: m, modele: modele, me: moi, espace: espace, ouvrir: { _ in })
                            .navigationTitle(m.titre)
                    },
                    nom: "\(prefixe)__\(m.id)", api: api)
            } catch {
                echecs.append("\(m.id) : \(error)")
            }
        }
        let sans = api.routesAbsentes().joined(separator: "\n") + "\n"
        try sans.write(to: sortie.appendingPathComponent("\(prefixe)__routes_sans_fixture.txt"), atomically: true, encoding: .utf8)
        let liste = espace.modules.map(\.id).joined(separator: "\n") + "\n"
        try liste.write(to: sortie.appendingPathComponent("\(prefixe)__modules.txt"), atomically: true, encoding: .utf8)
        XCTAssertTrue(echecs.isEmpty, "écrans non capturés : \(echecs.joined(separator: " ; "))")
    }
}
#endif
