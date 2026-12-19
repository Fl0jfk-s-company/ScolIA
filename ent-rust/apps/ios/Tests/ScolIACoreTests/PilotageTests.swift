import XCTest
@testable import ScolIACore

/// « Pilotage » (socle 47, lecture seule) : miroir de `PilotageTest.kt`.
final class PilotageTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let annee = AnneePilotage(id: "a1", libelle: "2026-2027", dateDebut: "2026-09-01", dateFin: "2027-07-04", courante: true)

    func testBornesDesPeriodes() {
        XCTAssertEqual(Pilotage.bornes("mois", annee, "2026-12-19")?.fin, "2026-12-31")
        XCTAssertEqual(Pilotage.bornes("mois", annee, "2026-12-19")?.debut, "2026-12-01")
        XCTAssertEqual(Pilotage.bornes("mois", annee, "2027-02-10")?.fin, "2027-02-28")
        let bissextile = AnneePilotage(id: "a2", libelle: "x", dateDebut: "2027-09-01", dateFin: "2028-07-04", courante: false)
        XCTAssertEqual(Pilotage.bornes("mois", bissextile, "2028-02-10")?.fin, "2028-02-29")
        XCTAssertEqual(Pilotage.bornes("jour", annee, "2026-12-19")?.debut, "2026-12-19")
        XCTAssertEqual(Pilotage.bornes("annee", annee, "2026-12-19")?.fin, "2027-07-04")
        XCTAssertNil(Pilotage.bornes("mois", annee, "2026-08-20"))
        XCTAssertNil(Pilotage.bornes("semaine", annee, "2026-12-19"))
        XCTAssertNil(Pilotage.bornes("jour", annee, "pas une date"))
        let ancienne = AnneePilotage(id: "a0", libelle: "x", dateDebut: "2025-09-01", dateFin: "2026-07-04", courante: false)
        XCTAssertEqual(Pilotage.anneeCourante([ancienne, annee])?.id, "a1")
    }

    func testUneCelluleMasqueeNAfficheAucunNombre() {
        let masquee = ValeurPilotage(modaliteLibelle: "Seconde", diffusion: "masque_primaire")
        XCTAssertEqual(Pilotage.phrase(masquee), "— (Masqué : effectif trop faible pour être diffusé)")
        XCTAssertEqual(Pilotage.ligne(masquee), "Seconde : — (Masqué : effectif trop faible pour être diffusé)")
        XCTAssertEqual(Pilotage.phrase(ValeurPilotage(diffusion: "incomplet")), "— (Source incomplète : valeur non diffusée)")
        XCTAssertEqual(Pilotage.phrase(ValeurPilotage(diffusion: "publiable", numerateur: 12)), "12")
        XCTAssertEqual(Pilotage.phrase(ValeurPilotage(diffusion: "publiable", numerateur: 12.5, denominateur: 80)), "12,5 sur 80")
        XCTAssertEqual(Pilotage.ligne(ValeurPilotage(modaliteLibelle: "Terminale", diffusion: "publiable", numerateur: 10, denominateur: 80, effectifBase: 80, taux: "≈ 12 %")), "Terminale : ≈ 12 % (sur 80)")
        XCTAssertEqual(Pilotage.calculeLe(ValeurPilotage(diffusion: "publiable", calculeLe: "2026-12-18T22:30:00Z")), "Calculé le 18/12/2026")
        XCTAssertEqual(Pilotage.calculeLe(ValeurPilotage(diffusion: "publiable")), "")
    }

    func testComparaisonSansEcartChiffre() {
        let sans = ComparaisonPilotage(code: "effectifs.au_jour", actuelle: [ValeurPilotage(diffusion: "publiable", numerateur: 120)], periodePrecedenteId: nil, precedente: [])
        XCTAssertEqual(Pilotage.lignesComparaison(sans), ["Cette période :", "120", "Même période l'an dernier :", Pilotage.nonCalculee])
        let avec = ComparaisonPilotage(code: "x", actuelle: [], periodePrecedenteId: "p0", precedente: [ValeurPilotage(diffusion: "masque_primaire")])
        XCTAssertTrue(Pilotage.lignesComparaison(avec).last!.hasPrefix("— (Masqué"))
        XCTAssertFalse(Pilotage.lignesComparaison(avec).contains { $0.contains("écart") })
    }

    func testParcoursAnneePeriodeTableauEtComparaison() async throws {
        let s = FauxServeur([
            "GET /referentiel/annees-statut": (200, #"[{"id":"a1","libelle":"2026-2027","date_debut":"2026-09-01","date_fin":"2027-07-04","courante":true,"statut":"courante"}]"#),
            "POST /pilotage/periodes": (201, #"{"id":"p1"}"#),
            "GET /pilotage/tableau?profil=direction&periode_id=p1": (200, #"{"profil":"direction","modele_etablissement":false,"periode_id":"p1","tuiles":[{"code":"assiduite.taux_absenteisme_depp","libelle":"Absentéisme","largeur":1,"epinglee":false,"valeurs":null},{"code":"effectifs.au_jour","libelle":"Effectifs","largeur":2,"epinglee":true,"valeurs":[{"modalite_id":null,"modalite_libelle":null,"diffusion":"publiable","numerateur":120.0,"denominateur":null,"effectif_base":null,"taux":null,"fiabilite_pct":null,"calcule_le":"2026-12-18T22:30:00Z"}]}]}"#),
            "GET /pilotage/comparaison?code=effectifs.au_jour&periode_id=p1": (200, #"{"code":"effectifs.au_jour","periode_id":"p1","actuelle":[{"diffusion":"publiable","numerateur":120.0,"calcule_le":"2026-12-18T22:30:00Z"}],"periode_precedente_id":null,"precedente":[]}"#),
        ])
        let c = client(s)
        let a = try XCTUnwrap(Pilotage.anneeCourante(try await c.anneesPilotage()))
        let b = try XCTUnwrap(Pilotage.bornes("mois", a, "2026-12-19"))
        let p = try await c.ouvrirPeriodePilotage(a, nature: "mois", debut: b.debut, fin: b.fin, cle: "k1")
        XCTAssertEqual(p.id, "p1")
        let corps = String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? ""
        for morceau in [#""annee_id":"a1""#, #""nature":"mois""#, #""debut":"2026-12-01""#, #""fin":"2026-12-31""#] {
            XCTAssertTrue(corps.contains(morceau), corps)
        }
        let t = try await c.tableauPilotage("direction", "p1")
        let tuiles = Pilotage.trier(t.tuiles ?? [])
        XCTAssertEqual(tuiles.map(\.code), ["effectifs.au_jour", "assiduite.taux_absenteisme_depp"])
        XCTAssertNil(tuiles[1].valeurs)
        XCTAssertEqual(Pilotage.ligne(tuiles[0].valeurs![0]), "120")
        let cmp = try await c.comparaisonPilotage("effectifs.au_jour", "p1")
        XCTAssertEqual(Pilotage.lignesComparaison(cmp).last, Pilotage.nonCalculee)
    }

    func testLePilotageSeMontreAvecLeDroitDeLecture() {
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: [Droit(action: "pilotage.lire", portee: "etablissement")]).contient(.pilotage))
        XCTAssertFalse(Capacites.espace(me: me("direction"), droits: [Droit(action: "pilotage.parametrer", portee: "etablissement")]).contient(.pilotage))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cahier.ecrire", portee: "mes_classes")]).contient(.pilotage))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.pilotage))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        let a = AnneePilotage(id: "a1", libelle: "2026-2027", dateDebut: "2026-09-01", dateFin: "2027-07-04", courante: true)
        try await ContratModule.verifier("pilotage", cas: [
            "annees": { _ = try await $0.anneesPilotage() },
            "periode": { _ = try await $0.ouvrirPeriodePilotage(a, nature: "mois", debut: "2026-12-01", fin: "2026-12-31") },
            "tableau": { _ = try await $0.tableauPilotage("direction", "p1") },
            "comparaison": { _ = try await $0.comparaisonPilotage("effectifs.au_jour", "p1") },
        ])
    }
}
