import XCTest
@testable import ScolIACore

/// Filet du refactor « registre de modules » (miroir de `CapacitesCaracterisationTest.kt`) : l'espace calculé pour chaque
/// profil et chaque combinaison de droits (2^12 jeux par profil) reste identique à celui d'avant le refactor. L'empreinte
/// (FNV-1a 64 bits) est partagée avec Kotlin dans `contrat/mobile/regles/espaces_fnv.txt` : les deux plateformes calculent
/// donc strictement les mêmes espaces.
final class CapacitesCaracterisationTests: XCTestCase {
    private let atomes: [Droit] = [
        Droit(action: "absences.lire", portee: "etablissement"), Droit(action: "absences.lire", portee: "mes_classes"),
        Droit(action: "absences.lire", portee: "mes_groupes"), Droit(action: "absences.declarer", portee: "mes_classes"),
        Droit(action: "appel.verifier", portee: "etablissement"), Droit(action: "absences.justifier", portee: "etablissement"),
        Droit(action: "assiduite.signaler", portee: "etablissement"), Droit(action: "notes.saisir", portee: "mes_classes"),
        Droit(action: "violations.declarer", portee: "etablissement"), Droit(action: "agenda.lieux.lire", portee: "etablissement"),
        Droit(action: "amenagements.lire", portee: "designes"), Droit(action: "eleves.annuaire", portee: "etablissement"),
    ]

    /// Seuls les modules d'origine sont figés : un module neuf a son propre test et ne change pas l'empreinte.
    private let historiques = Set(ModulesHistoriques.declarations.map(\.module))

    private func me(_ role: String, eleveId: String? = nil, portee: String = "complete") -> Me {
        Me(userId: "u1", email: "p@ent.test", etablissementId: "e1", role: role, eleveId: eleveId, portee: portee)
    }

    func testEspaceInchangePourChaqueProfilEtChaqueJeuDeDroits() throws {
        var sortie = ""
        let historiques = Set(ModulesHistoriques.declarations.map(\.module))
        let profils = [me("eleve", eleveId: "x1"), me("parent"), me("prof"), me("prof", portee: "enrolement")]
        for p in profils {
            for masque in 0 ..< (1 << atomes.count) {
                let droits = atomes.enumerated().filter { masque & (1 << $0.offset) != 0 }.map(\.element)
                let e = Capacites.espace(me: p, droits: droits)
                sortie += "\(p.role)|\(masque)|\(e.modules.filter { historiques.contains($0) }.map { String($0.ordre) }.joined(separator: ","))|\(e.enrolementRequis)\(e.enseigne)\n"
            }
        }
        var h: UInt64 = 0xcbf29ce484222325
        for b in sortie.utf8 { h = (h ^ UInt64(b)) &* 1099511628211 }
        let attendu = try String(contentsOf: ContratMb2Tests.dossier.appendingPathComponent("regles/espaces_fnv.txt"), encoding: .utf8)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        XCTAssertEqual(String(format: "%016llx", h), attendu)
    }
}
