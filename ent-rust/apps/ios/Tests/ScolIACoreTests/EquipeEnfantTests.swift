import XCTest
@testable import ScolIACore

/// L'équipe de mon enfant (personnels, socle 6, P12) : miroir d'`EquipeEnfantTest.kt`.
final class EquipeEnfantTests: XCTestCase {
    private func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func testFamilleEtEleveSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.equipeEnfant))
        XCTAssertTrue(Capacites.espace(me: me("eleve"), droits: []).contient(.equipeEnfant))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "personnels.services.lire", portee: "etablissement")]).contient(.equipeEnfant))
    }

    func testRolesEnClairEtProfesseurPrincipalEnTete() {
        let rogue = MembreEquipe(agentId: "a", nom: "M. Rogue", raisons: [RaisonEquipe(code: "titulaire", libelle: "Potions"), RaisonEquipe(code: "titulaire", libelle: "Potions")])
        let pp = MembreEquipe(agentId: "b", nom: "Mme McGonagall", raisons: [RaisonEquipe(code: "titulaire", libelle: "Métamorphose"), RaisonEquipe(code: "mission", libelle: "Professeur principal")])
        let remplacant = MembreEquipe(agentId: "c", raisons: [RaisonEquipe(code: "suppleant", libelle: "Runes")])
        XCTAssertEqual(EquipeEnfant.roles(rogue), "Potions")
        XCTAssertEqual(EquipeEnfant.roles(pp), "Métamorphose, Professeur principal")
        XCTAssertEqual(EquipeEnfant.roles(remplacant), "Runes (remplacement)")
        XCTAssertEqual(EquipeEnfant.nom(remplacant), "Membre de l'équipe")
        XCTAssertEqual(EquipeEnfant.trier([rogue, remplacant, pp]).map(\.agentId), ["b", "a", "c"])
    }

    func testContrat() async throws {
        try await ContratModule.verifier("equipe_enfant", cas: [
            "equipe": { c in let e = try await c.equipeDeLEleve("e1"); XCTAssertEqual(e.membres.count, 2) },
        ])
    }
}
