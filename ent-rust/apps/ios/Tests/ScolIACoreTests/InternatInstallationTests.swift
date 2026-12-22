import XCTest
@testable import ScolIACore

/// « Internat : installation et bilan » (socle 41, famille) : miroir d'`InternatInstallationTest.kt`.
final class InternatInstallationTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let creneaux = #"{"campagne_id":"c1","titre":"Rentrée","lieu":"Accueil","ouverte":true,"ouverte_du":"2026-08-17","ouverte_au":"2026-08-30","creneaux":[{"jour":"2026-08-31","debut":"10:00:00","fin":"10:30:00","places":4,"restantes":1},{"jour":"2026-08-31","debut":"09:00:00","fin":"09:30:00","places":4,"restantes":2},{"jour":"2026-08-31","debut":"09:30:00","fin":"10:00:00","places":4,"restantes":0}]}"#

    func testLectureOrdreEtatEtReservation() async throws {
        let s = FauxServeur([
            "GET /internat/installation/famille": (200, #"[{"eleve_id":"e1","prenom":"Léa","creneaux":\#(creneaux),"reservation":{"id":"r1","campagne_id":"c1","eleve_id":"e1","jour":"2026-08-31","debut":"09:00:00","fin":"09:30:00","statut":"confirmee","par_l_internat":false}},{"eleve_id":"e2","prenom":"Adam","creneaux":{"campagne_id":"c1","titre":"Rentrée","ouverte":false,"creneaux":[]}}]"#),
            "POST /internat/installation/reservations": (200, #"{"id":"r2","campagne_id":"c1","eleve_id":"e1","jour":"2026-08-31","debut":"10:00:00","fin":"10:30:00","statut":"confirmee","par_l_internat":false,"remplace_id":"r1"}"#),
            "POST /internat/installation/reservations/r2/annuler": (200, #"{"id":"r2","campagne_id":"c1","eleve_id":"e1","jour":"2026-08-31","debut":"10:00:00","fin":"10:30:00","statut":"annulee","par_l_internat":false}"#),
        ])
        let c = client(s)
        let l = InternatInstallation.trier(try await c.installationsFamille())
        XCTAssertEqual(l.map(\.eleveId), ["e1", "e2"])
        let lea = l[0]
        let propo = InternatInstallation.proposables(lea)
        XCTAssertEqual(propo.map(\.debut), ["09:00:00", "10:00:00"])
        XCTAssertTrue(InternatInstallation.estLeSien(lea, propo[0]))
        XCTAssertFalse(InternatInstallation.estLeSien(lea, propo[1]))
        XCTAssertEqual(InternatInstallation.etat(lea), "Installation de Léa : Lundi 31 août, de 9 h 00 à 9 h 30.")
        XCTAssertEqual(InternatInstallation.etat(l[1]), InternatInstallation.fenetreFermee)
        XCTAssertTrue(InternatInstallation.proposables(l[1]).isEmpty)
        let saisie = ReservationInstallationSaisie(campagneId: "c1", eleveId: "e1", jour: "2026-08-31", debut: "10:00:00")
        let r = try await c.reserverInstallation(saisie, cle: "k1")
        XCTAssertEqual(r.id, "r2")
        let corps = String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? ""
        for morceau in [#""campagne_id":"c1""#, #""eleve_id":"e1""#, #""jour":"2026-08-31""#, #""debut":"10:00:00""#] {
            XCTAssertTrue(corps.contains(morceau), corps)
        }
        XCTAssertEqual(InternatInstallation.intentionReserver(saisie), "internat-installation-reserver:e1:2026-08-31:10:00:00")
        let a = try await c.annulerInstallation("r2", cle: "k2")
        XCTAssertEqual(a.statut, "annulee")
        XCTAssertFalse(InternatInstallation.active(a))
    }

    func testEtatsCompletFermeEtReserveParLInternat() {
        let ferme = InstallationFamille(eleveId: "e1", prenom: "Léa", creneaux: CreneauxInstallation(campagneId: "c1", titre: "Rentrée", ouverte: false))
        XCTAssertEqual(InternatInstallation.etat(ferme), InternatInstallation.fenetreFermee)
        let plein = InstallationFamille(
            eleveId: "e1", prenom: "Léa",
            creneaux: CreneauxInstallation(campagneId: "c1", titre: "Rentrée", ouverte: true, creneaux: [CreneauInstallation(jour: "2026-08-31", debut: "09:00:00", fin: "09:30:00", places: 4, restantes: 0)])
        )
        XCTAssertEqual(InternatInstallation.etat(plein), InternatInstallation.complet)
        let libre = InstallationFamille(
            eleveId: "e1", prenom: "Léa",
            creneaux: CreneauxInstallation(campagneId: "c1", titre: "Rentrée", ouverte: true, creneaux: [CreneauInstallation(jour: "2026-08-31", debut: "09:00:00", fin: "09:30:00", places: 4, restantes: 1)])
        )
        XCTAssertEqual(InternatInstallation.etat(libre), "Choisissez un créneau pour l'installation de Léa.")
        let parInternat = InstallationFamille(
            eleveId: "e1", prenom: "Léa", creneaux: libre.creneaux,
            reservation: ReservationInstallation(id: "r", campagneId: "c1", eleveId: "e1", jour: "2026-08-31", debut: "09:00:00", fin: "09:30:00", statut: "confirmee", parLInternat: true)
        )
        XCTAssertTrue(InternatInstallation.etat(parInternat).hasSuffix("(réservé par l'internat)."))
        XCTAssertEqual(InternatInstallation.consequenceAnnulation(libre), "Vous pourrez choisir un autre créneau si des places restent.")
        XCTAssertEqual(InternatInstallation.consequenceAnnulation(ferme), "Vous ne pourrez plus réserver : contactez l'internat.")
        XCTAssertEqual(InternatInstallation.familleReserver("e1"), "internat-installation-reserver:e1:")
        let annulee = InstallationFamille(
            eleveId: "e1", prenom: "Léa", creneaux: libre.creneaux,
            reservation: ReservationInstallation(id: "r", campagneId: "c1", eleveId: "e1", jour: "2026-08-31", debut: "09:00:00", fin: "09:30:00", statut: "annulee")
        )
        XCTAssertEqual(InternatInstallation.etat(annulee), "Choisissez un créneau pour l'installation de Léa.")
    }

    func testHeuresEtLibelles() {
        XCTAssertEqual(InternatInstallation.heure("09:05:00"), "9 h 05")
        XCTAssertEqual(InternatInstallation.heure("14:30"), "14 h 30")
        XCTAssertEqual(InternatInstallation.heure("bientôt"), "bientôt")
        XCTAssertEqual(InternatInstallation.heure("25:00"), "25:00")
        XCTAssertEqual(InternatInstallation.plage("09:00:00", "09:30:00"), "de 9 h 00 à 9 h 30")
        XCTAssertEqual(InternatInstallation.libelleNature("nuits"), "Nuits")
        XCTAssertEqual(InternatInstallation.libelleNature("sortie_a_venir"), "Sortie à venir")
        XCTAssertEqual(InternatInstallation.libelleNature("autre"), "Information")
    }

    func testBilansPublies() async throws {
        let s = FauxServeur([
            "GET /internat/bilans/famille?eleve_id=e%201": (200, #"[{"id":"b1","semaine_du":"2026-09-07","publie_le":"2026-09-13T17:00:00Z","lignes":[{"nature":"nuits","texte":"5 nuits sur 5."}]},{"id":"b2","semaine_du":"2026-09-14","publie_le":"2026-09-20T17:00:00Z","lignes":[]}]"#),
        ])
        let l = InternatInstallation.ordonnerBilans(try await client(s).bilansInternatFamille("e 1"))
        XCTAssertEqual(l.map(\.id), ["b2", "b1"])
        XCTAssertEqual(InternatInstallation.titreBilan(l[0]), "Semaine du 14/09/2026")
        XCTAssertEqual(l[1].lignes?.first?.texte, "5 nuits sur 5.")
    }

    func testLeModuleSeMontreAuxFamillesSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.internatInstallation))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.internatInstallation))
        XCTAssertFalse(Capacites.espace(me: me("direction"), droits: [Droit(action: "internat.lire", portee: "etablissement")]).contient(.internatInstallation))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.internatInstallation))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("internat_installation", cas: [
            "installation": { _ = try await $0.installationsFamille() },
            "reserver": { _ = try await $0.reserverInstallation(ReservationInstallationSaisie(campagneId: "c1", eleveId: "e1", jour: "2026-08-31", debut: "09:00:00")) },
            "annuler": { _ = try await $0.annulerInstallation("r1") },
            "bilans": { _ = try await $0.bilansInternatFamille("e1") },
        ])
    }
}
