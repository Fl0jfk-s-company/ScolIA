#if os(iOS)
import ScolIACore
import SwiftUI

/// Vie scolaire de l'enfant (socle 20), miroir de `DisciplineFamille.kt`, en lecture seule : punitions et retenues,
/// procédures disciplinaires, suivis éducatifs. Contester, déposer des observations et signer se font sur le web.
struct EcranDisciplineFamille: View {
    let modele: AppModele

    var body: some View {
        AvecEnfants(modele: modele) { enfant in
            List {
                if !DisciplineFamille.peutLire(enfant) {
                    Text(DisciplineFamille.sansDroit)
                } else {
                    Section("Punitions et retenues") {
                        Chargeur(modele: modele, cle: "punitions-\(enfant.id)", charger: {
                            Lecture(valeur: DisciplineFamille.ordonnerPunitions(try await modele.client!.punitionsFamille(enfant.id)), horsLigne: false, horodatage: Date())
                        }) { l, _ in
                            if l.isEmpty { Text("Aucune punition pour \(enfant.prenom).") }
                            ForEach(l) { p in
                                VStack(alignment: .leading) {
                                    Ligne(titre: p.typeLibelle, detail: DisciplineFamille.detailPunition(p))
                                    ForEach(DisciplineFamille.complementsPunition(p), id: \.self) { Text($0).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                                }
                            }
                        }
                    }
                    Section("Faits signalés") {
                        Chargeur(modele: modele, cle: "faits-\(enfant.id)", charger: {
                            Lecture(valeur: FaitsFamille.ordonner(try await modele.client!.faitsFamille(enfant.id)), horsLigne: false, horodatage: Date())
                        }) { l, _ in
                            if l.isEmpty { Text("Aucun fait signalé pour \(enfant.prenom).") }
                            ForEach(l) { f in
                                VStack(alignment: .leading) {
                                    Ligne(titre: FaitsFamille.titre(f), detail: FaitsFamille.detail(f))
                                    ForEach(FaitsFamille.complements(f), id: \.self) { Text($0).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                                }
                            }
                            Text(FaitsFamille.mention).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                        }
                    }
                    Section("Procédures disciplinaires") {
                        Chargeur(modele: modele, cle: "procedures-\(enfant.id)", charger: {
                            Lecture(valeur: try await modele.client!.proceduresFamille(enfant.id), horsLigne: false, horodatage: Date())
                        }) { l, _ in
                            if l.isEmpty { Text("Aucune procédure pour \(enfant.prenom).") }
                            ForEach(l) { p in
                                VStack(alignment: .leading) {
                                    Ligne(titre: "Procédure disciplinaire", detail: DisciplineFamille.detailProcedure(p))
                                    ForEach(DisciplineFamille.complementsProcedure(p), id: \.self) { Text($0).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                                }
                            }
                        }
                    }
                    Section("Suivis éducatifs") {
                        Chargeur(modele: modele, cle: "suivis-\(enfant.id)", charger: {
                            Lecture(valeur: DisciplineFamille.ordonnerSuivis(try await modele.client!.suivisFamille(enfant.id)), horsLigne: false, horodatage: Date())
                        }) { l, _ in
                            if l.isEmpty { Text("Aucun suivi pour \(enfant.prenom).") }
                            ForEach(l) { s in
                                VStack(alignment: .leading) {
                                    Ligne(titre: DisciplineFamille.lisible(s.motif), detail: DisciplineFamille.detailSuivi(s))
                                    ForEach(Array(s.entrees.enumerated()), id: \.offset) { _, e in
                                        Text(DisciplineFamille.ligneEntree(e)).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                                    }
                                }
                            }
                        }
                    }
                    Section { Text(DisciplineFamille.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                }
            }
        }
        .navigationTitle("Vie scolaire de l'enfant")
        .masqueSiCapture()
    }
}

/// Écran du module (registre).
let ecranDisciplineFamille = EcranDeclare(.disciplineFamille) { EcranDisciplineFamille(modele: $0.modele) }
#endif
