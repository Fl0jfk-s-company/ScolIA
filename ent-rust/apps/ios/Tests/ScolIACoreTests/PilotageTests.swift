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

    let periodes = [
        PeriodePilotage(id: "pj", nature: "jour", debut: "2026-12-19", fin: "2026-12-19"),
        PeriodePilotage(id: "pm", nature: "mois", debut: "2026-12-01", fin: "2026-12-31"),
        PeriodePilotage(id: "pm0", nature: "mois", debut: "2026-11-01", fin: "2026-11-30"),
        PeriodePilotage(id: "pa", nature: "annee", debut: "2026-09-01", fin: "2027-07-04"),
        PeriodePilotage(id: "pa0", nature: "annee", debut: "2025-09-01", fin: "2026-07-04"),
    ]

    func testPeriodeDuJour() {
        XCTAssertEqual(Pilotage.periodeDuJour(periodes, "jour", "2026-12-19")?.id, "pj")
        XCTAssertEqual(Pilotage.periodeDuJour(periodes, "mois", "2026-12-19")?.id, "pm")
        XCTAssertEqual(Pilotage.periodeDuJour(periodes, "mois", "2026-11-30")?.id, "pm0")
        XCTAssertEqual(Pilotage.periodeDuJour(periodes, "annee", "2026-12-19")?.id, "pa")
        XCTAssertNil(Pilotage.periodeDuJour(periodes, "jour", "2026-12-20"))
        XCTAssertNil(Pilotage.periodeDuJour(periodes, "semaine", "2026-12-19"))
        XCTAssertNil(Pilotage.periodeDuJour(periodes, "mois", "pas une date"))
        XCTAssertNil(Pilotage.periodeDuJour([], "mois", "2026-12-19"))
        let voisines = [PeriodePilotage(id: "v0", nature: "annee", debut: "2025-09-01", fin: "2026-09-01"), PeriodePilotage(id: "v1", nature: "annee", debut: "2026-09-01", fin: "2027-07-04")]
        XCTAssertEqual(Pilotage.periodeDuJour(voisines, "annee", "2026-09-01")?.id, "v1")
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

    func testParcoursPeriodeTableauEtComparaison() async throws {
        let s = FauxServeur([
            "GET /pilotage/periodes?nature=mois": (200, #"[{"id":"p1","annee_id":"a1","nature":"mois","debut":"2026-12-01","fin":"2026-12-31"},{"id":"p0","annee_id":"a1","nature":"mois","debut":"2026-11-01","fin":"2026-11-30"}]"#),
            "GET /pilotage/tableau?profil=direction&periode_id=p1": (200, #"{"profil":"direction","modele_etablissement":false,"periode_id":"p1","tuiles":[{"code":"assiduite.taux_absenteisme_depp","libelle":"Absentéisme","largeur":1,"epinglee":false,"valeurs":null},{"code":"effectifs.au_jour","libelle":"Effectifs","largeur":2,"epinglee":true,"valeurs":[{"modalite_id":null,"modalite_libelle":null,"diffusion":"publiable","numerateur":120.0,"denominateur":null,"effectif_base":null,"taux":null,"fiabilite_pct":null,"calcule_le":"2026-12-18T22:30:00Z"}]}]}"#),
            "GET /pilotage/comparaison?code=effectifs.au_jour&periode_id=p1": (200, #"{"code":"effectifs.au_jour","periode_id":"p1","actuelle":[{"diffusion":"publiable","numerateur":120.0,"calcule_le":"2026-12-18T22:30:00Z"}],"periode_precedente_id":null,"precedente":[]}"#),
        ])
        let c = client(s)
        let liste = try await c.periodesPilotage("mois")
        let p = try XCTUnwrap(Pilotage.periodeDuJour(liste, "mois", "2026-12-19"))
        XCTAssertEqual(p.id, "p1")
        XCTAssertTrue(s.recues.allSatisfy { $0.methode == "GET" })
        let t = try await c.tableauPilotage("direction", p.id)
        let tuiles = Pilotage.trier(t.tuiles ?? [])
        XCTAssertEqual(tuiles.map(\.code), ["effectifs.au_jour", "assiduite.taux_absenteisme_depp"])
        XCTAssertNil(tuiles[1].valeurs)
        XCTAssertEqual(Pilotage.ligne(tuiles[0].valeurs![0]), "120")
        let cmp = try await c.comparaisonPilotage("effectifs.au_jour", p.id)
        XCTAssertEqual(Pilotage.lignesComparaison(cmp).last, Pilotage.nonCalculee)
    }

    func testSeulsLesProfilsPermisSontProposes() {
        let p = Pilotage.profilsProposes(["cpe", "dpo", "inconnu"])
        XCTAssertEqual(p.map { $0.code }, ["cpe", "dpo"])
        XCTAssertEqual(Pilotage.profilAffiche("direction", p), "cpe")
        XCTAssertEqual(Pilotage.profilAffiche("dpo", p), "dpo")
        XCTAssertNil(Pilotage.profilAffiche("direction", []))
    }

    func testLePilotageSeMontreAvecLeDroitDeLecture() {
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: [Droit(action: "pilotage.lire", portee: "etablissement")]).contient(.pilotage))
        XCTAssertFalse(Capacites.espace(me: me("direction"), droits: [Droit(action: "pilotage.parametrer", portee: "etablissement")]).contient(.pilotage))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cahier.ecrire", portee: "mes_classes")]).contient(.pilotage))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.pilotage))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("pilotage", cas: [
            "periodes": { _ = try await $0.periodesPilotage("mois") },
            "profils": { _ = try await $0.profilsPilotage() },
            "tableau": { _ = try await $0.tableauPilotage("direction", "p1") },
            "comparaison": { _ = try await $0.comparaisonPilotage("effectifs.au_jour", "p1") },
        ])
    }
}
