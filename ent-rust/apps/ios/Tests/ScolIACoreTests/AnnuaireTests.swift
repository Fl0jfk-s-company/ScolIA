import XCTest
@testable import ScolIACore

/// Annuaire interne et mon service (personnels, socle 6, P12) : miroir de `AnnuaireTest.kt`.
final class AnnuaireTests: XCTestCase {
    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func testModulesSelonLesDroits() {
        let prof = Capacites.espace(me: me("prof"), droits: [Droit(action: "absences.lire", portee: "mes_classes"), Droit(action: "personnels.annuaire", portee: "etablissement")])
        XCTAssertTrue(prof.contient(.annuaire))
        XCTAssertTrue(prof.contient(.monService), "l'enseignant voit ses heures")
        XCTAssertEqual(prof.modules.last, .profil)
        let secretaire = Capacites.espace(me: me("secretaire"), droits: [Droit(action: "personnels.annuaire", portee: "etablissement")])
        XCTAssertTrue(secretaire.contient(.annuaire))
        XCTAssertFalse(secretaire.contient(.monService))
        XCTAssertFalse(Capacites.espace(me: me("secretaire"), droits: []).contient(.annuaire))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: [Droit(action: "personnels.annuaire", portee: "etablissement")]).contient(.annuaire))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.monService))
    }

    func testRechercheNettoyeeEtBornee() {
        XCTAssertEqual(Annuaire.recherche("  rogue\tpotions \n"), "rogue potions")
        XCTAssertEqual(Annuaire.recherche(String(repeating: "x", count: 500)).count, Annuaire.rechercheMax)
        XCTAssertEqual(Annuaire.recherche("   "), "")
    }

    func testLignesEnClair() {
        XCTAssertEqual(Annuaire.ligne(AgentResume(agentId: "g1", nomAffiche: "Severus Rogue", fonctionLibelle: "Professeur de potions")), "Severus Rogue · Professeur de potions")
        XCTAssertEqual(Annuaire.ligne(AgentResume(agentId: "g2", nomAffiche: "Mme Chen", etat: "suspendu")), "Mme Chen · accès suspendu")
        XCTAssertEqual(Annuaire.heures(3), "3 h")
        XCTAssertEqual(Annuaire.heures(1.5), "1,5 h")
        XCTAssertEqual(Annuaire.heures(2.25), "2,25 h")
        let s = ServiceAgent(id: "s1", matiereLibelle: "Potions", modalite: "classe", heuresHebdo: 3, du: "2026-09-01", au: "2027-07-04")
        XCTAssertEqual(Annuaire.ligneService(s), "Potions · 3 h par semaine · du 01/09/2026 au 04/07/2027")
        XCTAssertEqual(Annuaire.ligneService(ServiceAgent(id: "s2", matiereLibelle: "Potions", heuresAnnuelles: 36, vacant: true)), "Potions · 36 h par an · sans intervenant")
        XCTAssertEqual(Annuaire.ligneService(ServiceAgent(id: "s3")), "Service")
        XCTAssertEqual(Annuaire.bilanHeures(MesServices(le: "2026-12-05", heuresAttribuees: 18, heuresDues: 18)), "18 h attribuées sur 18 h dues")
        XCTAssertEqual(Annuaire.bilanHeures(MesServices(le: "2026-12-05", heuresAttribuees: 6)), "6 h attribuées")
        XCTAssertEqual(Annuaire.libelleAlerte("inconnue"), "Point à vérifier avec la direction.")
    }

    func testLaPresenceSeDemandeAvecLeDroit() {
        let avec = Capacites.espace(me: me("cpe"), droits: [Droit(action: "edt.maintenant_lire", portee: "etablissement")])
        let a = AgentResume(agentId: "g1", nomAffiche: "Severus Rogue", userId: "u1")
        XCTAssertTrue(Annuaire.presenceDemandable(a, espace: avec))
        XCTAssertFalse(Annuaire.presenceDemandable(a, espace: Capacites.espace(me: me("cpe"), droits: [])))
        XCTAssertFalse(Annuaire.presenceDemandable(AgentResume(agentId: "g1", nomAffiche: "S"), espace: avec))
        XCTAssertFalse(Annuaire.presenceDemandable(AgentResume(agentId: "g1", nomAffiche: "S", etat: "parti", userId: "u1"), espace: avec))
        XCTAssertEqual(Annuaire.phrasePresence(PresenceProfesseur(present: false)), "Pas de cours prévu en ce moment.")
    }

    func testRoutesAppelees() async throws {
        let s = FauxServeur([
            "GET /personnels/annuaire?q=rogue%20p&limite=50": (200, #"[{"agent_id":"g1","nom_affiche":"Severus Rogue","fonction_code":"prof","fonction_libelle":"Professeur","famille":"enseignant","etat":"actif","email":"s@x.fr","user_id":null,"identite_restreinte":false}]"#),
            "GET /personnels/moi/services": (200, #"{"le":"2026-12-05","agent_id":"g1","services":[{"id":"s1","annee_id":"y","matiere_libelle":"Potions","modalite":"classe","heures_hebdo":3.0,"etat":"ouvert","source":"x","vacant":false,"intervenants":[],"alertes":[]}],"heures_attribuees":3.0,"heures_dues":null,"alertes":[{"code":"vacant"}]}"#),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
        let a = try await c.annuaire(recherche: Annuaire.recherche(" rogue p "))
        XCTAssertEqual(a.first?.nomAffiche, "Severus Rogue")
        let m = try await c.mesServices()
        XCTAssertEqual(m.services.first?.matiereLibelle, "Potions")
        XCTAssertEqual(m.alertes.map(\.code), ["vacant"])
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("annuaire", cas: [
            "annuaire": { _ = try await $0.annuaire(recherche: "") },
            "mes_services": { _ = try await $0.mesServices() },
            "presence": { c in let p = try await c.presenceMaintenant("u1"); XCTAssertTrue(p.present) },
        ])
    }
}
