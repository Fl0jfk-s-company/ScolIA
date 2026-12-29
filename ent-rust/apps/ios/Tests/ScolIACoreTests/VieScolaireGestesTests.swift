import XCTest
@testable import ScolIACore

/// Signalement de harcèlement, punitions, objets confisqués et fiche d'urgence : miroir de `VieScolaireGestesTest.kt`.
final class VieScolaireGestesTests: XCTestCase {
    private func visible(_ d: DeclarationModule, _ profil: Profil, _ droits: [Droit] = []) -> Bool {
        d.visiblePour(ContexteModule(profil: profil, droits: droits, enseigne: false, dejaVisibles: []))
    }

    func testVisibiliteSelonLeProfilEtLesDroits() {
        for p in [Profil.personnel, .eleve, .famille] { XCTAssertTrue(visible(SignalementHarcelement.declaration, p)) }
        let donner = Droit(action: "punitions.donner", portee: "mes_classes")
        let retenues = Droit(action: "discipline.retenues.gerer", portee: "etablissement")
        let urgence = Droit(action: "sante.urgence.ouvrir", portee: "etablissement")
        XCTAssertTrue(visible(Confiscations.declaration, .personnel, [donner]))
        XCTAssertFalse(visible(Confiscations.declaration, .famille, [donner]))
        XCTAssertTrue(visible(MesPunitions.declaration, .personnel, [retenues]))
        XCTAssertFalse(visible(MesPunitions.declaration, .personnel, [Droit(action: "discipline.retenues.gerer", portee: "mes_classes")]))
        XCTAssertTrue(visible(FicheUrgenceEleve.declaration, .personnel, [urgence]))
        XCTAssertFalse(visible(FicheUrgenceEleve.declaration, .personnel, [donner]))
    }

    func testSaisiesBornees() {
        XCTAssertNil(SignalementHarcelement.erreur(nature: "menace", cadre: "trajet", recit: "Des faits"))
        XCTAssertEqual(SignalementHarcelement.erreur(nature: nil, cadre: "trajet", recit: "x"), "Choisissez de quoi il s'agit.")
        XCTAssertEqual(SignalementHarcelement.erreur(nature: "menace", cadre: nil, recit: "x"), "Indiquez où cela se passe.")
        XCTAssertEqual(SignalementHarcelement.erreur(nature: "menace", cadre: "trajet", recit: "  "), "Racontez les faits.")
        XCTAssertEqual(SignalementHarcelement.erreur(nature: "menace", cadre: "trajet", recit: String(repeating: "a", count: 4001)), "Récit : 4000 caractères au plus.")
        XCTAssertNil(Confiscations.erreur(eleveId: "e", objet: "telephone", description: ""))
        XCTAssertEqual(Confiscations.erreur(eleveId: nil, objet: "telephone", description: ""), "Choisissez l'élève.")
        XCTAssertEqual(Confiscations.erreur(eleveId: "e", objet: "telephone", description: String(repeating: "a", count: 201)), "Description : 200 caractères au plus.")
        for o in ["autre", "objet_dangereux"] {
            XCTAssertEqual(Confiscations.erreur(eleveId: "e", objet: o, description: "  "), "Décrivez l'objet.")
            XCTAssertNil(Confiscations.erreur(eleveId: "e", objet: o, description: "un briquet"))
        }
    }

    func testVieScolaireRendLesObjetsSansDroitDeConfisquer() {
        XCTAssertTrue(visible(Confiscations.declaration, .personnel, [Droit(action: "discipline.retenues.gerer", portee: "etablissement")]))
        XCTAssertFalse(visible(Confiscations.declaration, .personnel, [Droit(action: "discipline.retenues.gerer", portee: "mes_classes")]))
        XCTAssertFalse(visible(Confiscations.declaration, .personnel))
    }

    func testFicheUrgenceDitQuiNePeutPasVenirChercher() {
        let mere = PersonneAPrevenir(nom: "A. Roy", relation: "mere", telephone: nil, telephone2: nil, peutRecuperer: true)
        let pere = PersonneAPrevenir(nom: "B. Roy", relation: "pere", telephone: nil, telephone2: nil, peutRecuperer: false)
        XCTAssertEqual(FicheUrgenceEleve.detailPersonne(mere), "A. Roy · Mère · peut venir le chercher")
        XCTAssertEqual(FicheUrgenceEleve.detailPersonne(pere), "B. Roy · Père · ne peut pas venir le chercher")
        XCTAssertEqual(FicheUrgenceEleve.libelleRelation("voisine"), "voisine")
    }

    func testCleGardeeQuandLaDemandeADejaAbouti() {
        let e = ErreurApi.codee(409, ErreurCodee(code: "idempotence.non_rejouable", message: "déjà reçue", champs: [], reessayerApresS: nil, trace: nil))
        XCTAssertTrue(ClesIntention.incertaine(e))
    }

    func testNumeroComposable() {
        XCTAssertEqual(FicheUrgenceEleve.composable("+33 6 00 00 00 00"), "+33600000000")
        XCTAssertNil(FicheUrgenceEleve.composable("--"))
    }

    func testFixturesDuSignalement() async throws {
        try await ContratModule.verifier("signalement_harcelement", cas: [
            "signaler": { _ = try await $0.signalerHarcelement(SaisieSignalement(nature: "menace", cadre: "trajet", recit: "Faits")) },
            "miens": { _ = try await $0.mesSignalementsHarcelement() },
        ])
    }

    func testFixturesDesPunitions() async throws {
        try await ContratModule.verifier("mes_punitions", cas: [
            "miennes": { _ = try await $0.mesPunitions() },
            "a_suivre": { _ = try await $0.punitionsASuivre() },
            "effectuee": { try await $0.marquerPunitionFaite("p") },
        ])
    }

    func testFixturesDesConfiscations() async throws {
        try await ContratModule.verifier("confiscations", cas: [
            "liste": { _ = try await $0.objetsConfisques() },
            "confisquer": { try await $0.confisquerObjet(SaisieConfiscation(eleveId: "e", objet: "telephone", remisePrevue: "famille")) },
            "rendre": { try await $0.rendreObjet("o", aQui: "famille") },
        ])
    }

    func testFixturesDeLaFicheDUrgence() async throws {
        try await ContratModule.verifier("fiche_urgence", cas: [
            "ouvrir": { _ = try await $0.ouvrirFicheUrgence("e", motif: "malaise") },
        ])
    }
}
