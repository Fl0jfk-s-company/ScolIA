import XCTest
@testable import ScolIACore

final class EleveIntrouvableTests: XCTestCase {
    private let eleve = "00000000-0000-0000-0000-000000000007"
    private let id = "00000000-0000-0000-0000-00000000001f"

    func testContrat() async throws {
        let id = self.id
        let eleve = self.eleve
        try await ContratModule.verifier("eleve_introuvable", cas: [
            "liste": { _ = try await $0.recherchesEleves() },
            "detail": { _ = try await $0.rechercheEleve(id) },
            "ouvrir": { _ = try await $0.ouvrirRecherche(RechercheOuverture(eleveId: eleve, origine: "portail")) },
            "etape": { _ = try await $0.noterEtapeRecherche(id, EtapeSaisie(code: "verifier_appel", note: "")) },
            "clore": { _ = try await $0.cloreRecherche(id, ClotureRecherche(issue: "retrouve", compteRendu: "Au CDI.")) },
        ])
        try await ContratModule.verifier("sortie_demande", cas: [
            "liste": { _ = try await $0.demandesSortie(eleve) },
            "demander": { _ = try await $0.demanderSortie(eleve, DemandeSortieBody(jour: "2027-03-09", creneau: "midi", motif: "Rendez-vous médical")) },
        ])
    }
}
