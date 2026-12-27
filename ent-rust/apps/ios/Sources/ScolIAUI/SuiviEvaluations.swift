#if os(iOS)
import ScolIACore
import SwiftUI

let ecranAlertesCours = EcranDeclare(.alertesCours) { EcranAlertesCours(modele: $0.modele) }
let ecranEvaluationsNonPubliees = EcranDeclare(.evaluationsNonPubliees) { EcranEvaluationsNonPubliees(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func ouvertSinon<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

/// Suivi des évaluations (socle 21, V10 et V11), miroir de `SuiviEvaluations.kt` : lecture seule. Le serveur décide des
/// alertes (déterministes, sans score ni classement) et des droits. Réglage des seuils, alertes de classe, suites humaines et
/// statistiques : web. Aucun cache hors ligne.
struct EcranAlertesCours: View {
    let modele: AppModele
    @State private var cours: EnseignementEva?
    @State private var periode: PeriodeEva?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "alertes-cours", charger: {
                direct(try await ouvertSinon([EnseignementEva]()) { try await modele.client!.evaEnseignements() })
            }) { l, _ in
                Section("Mes cours") {
                    if l.isEmpty { Text("Aucun cours à afficher.") }
                    ForEach(l) { e in
                        Button {
                            cours = e
                            periode = nil
                        } label: {
                            Ligne(titre: e.libelle, droite: cours?.coursId == e.coursId ? "✓" : nil)
                        }
                        .frame(minHeight: 44)
                        .accessibilityIdentifier("alertes-cours-\(e.coursId)")
                    }
                }
            }
            if let c = cours {
                Chargeur(modele: modele, cle: "alertes-periodes-\(c.coursId)", charger: {
                    direct(try await ouvertSinon([PeriodeEva]()) { try await modele.client!.evaPeriodes(coursId: c.coursId) })
                }) { periodes, _ in
                    let choisie = periode ?? SuiviEvaluations.periodeParDefaut(periodes, jour: jourParis())
                    Section("Période") {
                        ForEach(periodes) { p in
                            Button { periode = p } label: { Ligne(titre: p.libelle, droite: choisie?.id == p.id ? "✓" : nil) }
                                .frame(minHeight: 44)
                                .accessibilityIdentifier("alertes-periode-\(p.id)")
                        }
                    }
                    if let p = choisie { AlertesVue(modele: modele, c: c, p: p) }
                }
            }
        }
        .navigationTitle("Élèves en difficulté")
    }

    private func jourParis() -> String {
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "Europe/Paris") ?? .current
        let p = cal.dateComponents([.year, .month, .day], from: Date())
        return String(format: "%04d-%02d-%02d", p.year ?? 1970, p.month ?? 1, p.day ?? 1)
    }
}

private struct AlertesVue: View {
    let modele: AppModele
    let c: EnseignementEva
    let p: PeriodeEva

    var body: some View {
        Chargeur(modele: modele, cle: "alertes-\(c.coursId)-\(p.id)", charger: {
            direct(try await modele.client!.alertesCours(coursId: c.coursId, periodeId: p.id))
        }) { a, _ in
            Section(a.coursLibelle) {
                Text(SuiviEvaluations.resume(a)).accessibilityIdentifier("alertes-resume")
                ForEach(SuiviEvaluations.elevesEnAlerte(a)) { e in
                    VStack(alignment: .leading, spacing: 4) {
                        Ligne(titre: SuiviEvaluations.nomComplet(e), droite: "Moy. \(SuiviEvaluations.moyenne(e.moyenneCoursM))")
                        ForEach(Array(e.alertes.enumerated()), id: \.offset) { _, al in
                            Text(al.libelle).font(Academie.police(.subheadline).bold())
                            ForEach(al.faits, id: \.self) { f in Text(f).font(Academie.police(.footnote)) }
                        }
                    }
                }
                if !a.mention.isEmpty { Text(a.mention).font(Academie.police(.footnote)) }
            }
        }
    }
}

/// Évaluations dont les résultats ne sont pas publiés depuis longtemps : la direction sait qui relancer (sur le web).
struct EcranEvaluationsNonPubliees: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "evaluations-non-publiees", charger: {
                direct(try await modele.client!.evaluationsNonPubliees())
            }) { n, _ in
                Section("Évaluations à publier") {
                    Text(SuiviEvaluations.resumeNonPubliees(n)).accessibilityIdentifier("non-publiees-resume")
                    ForEach(n.evaluations) { e in
                        VStack(alignment: .leading, spacing: 4) {
                            Ligne(titre: e.titre, detail: "\(e.coursLibelle) · \(SuiviEvaluations.jour(e.dateEval))", droite: SuiviEvaluations.retard(e))
                            Text(SuiviEvaluations.etat(e)).font(Academie.police(.footnote))
                        }
                    }
                }
            }
            Text("La relance des professeurs et la publication se font sur le web.").font(Academie.police(.footnote))
        }
        .navigationTitle("Évaluations à publier")
    }
}
#endif
