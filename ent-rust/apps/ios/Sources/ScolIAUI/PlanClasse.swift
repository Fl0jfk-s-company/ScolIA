#if os(iOS)
import ScolIACore
import SwiftUI

let ecranPlanClasse = EcranDeclare(.planClasse) { EcranPlanClasse(modele: $0.modele) }

/// Plan de classe (N5), miroir de `PlanClasse.kt` : on touche un élève puis la place voulue.
struct EcranPlanClasse: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "plan-cours", charger: {
                Lecture(valeur: try await modele.client!.coursDuPlan(), horsLigne: false, horodatage: Date())
            }) { l, _ in
                if l.isEmpty { Text("Aucun cours aujourd'hui.") }
                ForEach(l) { c in
                    NavigationLink {
                        PlanDuCoursEcran(modele: modele, cours: c)
                    } label: {
                        Ligne(titre: c.libelle, detail: c.cible)
                    }
                    .accessibilityIdentifier("cours-\(c.coursId)")
                }
            }
        }
        .navigationTitle("Plan de classe")
    }
}

private struct PlanDuCoursEcran: View {
    let modele: AppModele
    let cours: CoursPlan

    var body: some View {
        ScrollView {
            Chargeur(modele: modele, cle: "plan-\(cours.coursId)", charger: {
                Lecture(valeur: try await modele.client!.planClasse(cours.coursId), horsLigne: false, horodatage: Date())
            }) { p, _ in
                GrillePlanVue(modele: modele, depart: p)
            }
            .padding()
        }
        .navigationTitle(cours.libelle)
    }
}

private struct GrillePlanVue: View {
    let modele: AppModele
    @State private var enregistre: PlanClasse
    @State private var plan: PlanClasse
    @State private var choisi: String?
    @State private var info: String?
    @State private var erreur: String?
    @State private var occupe = false

    init(modele: AppModele, depart: PlanClasse) {
        self.modele = modele
        _enregistre = State(initialValue: depart)
        _plan = State(initialValue: depart)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if !plan.modifiable { Text("Lecture seule.") }
            Text("Tableau").font(.footnote).frame(maxWidth: .infinity)
            Divider()
            ScrollView(.horizontal) {
                VStack(spacing: 4) {
                    ForEach(1...max(plan.rangees, 1), id: \.self) { rang in
                        HStack(spacing: 4) {
                            ForEach(1...max(plan.colonnes, 1), id: \.self) { colonne in
                                place(rang, colonne)
                            }
                        }
                    }
                }
            }
            let restants = PlanClasseRegles.sansPlace(plan)
            if !restants.isEmpty {
                Text("Élèves sans place").font(.headline)
                ForEach(restants) { e in
                    Button("\(e.prenom) \(e.nom)") { choisi = choisi == e.id ? nil : e.id }
                        .buttonStyle(.bordered)
                        .tint(choisi == e.id ? .accentColor : .secondary)
                        .disabled(!plan.modifiable)
                        .accessibilityAddTraits(choisi == e.id ? .isSelected : [])
                }
            }
            if let info { Text(info).accessibilityIdentifier("plan-info") }
            if let erreur { MessageErreur(texte: erreur) }
            if plan.modifiable {
                Button("Enregistrer") { enregistrer() }
                    .buttonStyle(.borderedProminent)
                    .disabled(occupe || plan.places == enregistre.places)
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("plan-enregistrer")
            }
        }
    }

    private func place(_ rang: Int, _ colonne: Int) -> some View {
        let occupant = PlanClasseRegles.occupant(plan, rang, colonne)
        let nom = occupant.map { PlanClasseRegles.nom(plan, $0) } ?? ""
        let pris = occupant != nil && occupant == choisi
        return Button {
            toucher(rang, colonne)
        } label: {
            // Prénom et nom sur deux lignes, réduits si besoin : sinon les noms se coupent au milieu des mots.
            Text(plan.eleves.first { $0.id == occupant }.map { "\($0.prenom)\n\($0.nom)" } ?? "")
                .font(.footnote).multilineTextAlignment(.center).lineLimit(3).minimumScaleFactor(0.7).frame(width: 104, height: 56)
        }
        .buttonStyle(.bordered)
        .tint(pris ? .accentColor : .secondary)
        .disabled(!plan.modifiable)
        .accessibilityLabel("Rang \(rang), place \(colonne) : \(nom.isEmpty ? "libre" : nom)")
        .accessibilityAddTraits(pris ? .isSelected : [])
        .accessibilityIdentifier("place-\(rang)-\(colonne)")
    }

    private func toucher(_ rang: Int, _ colonne: Int) {
        if let eleve = choisi {
            plan = PlanClasseRegles.deplacer(plan, eleve, rang, colonne)
            choisi = nil
            info = nil
        } else {
            choisi = PlanClasseRegles.occupant(plan, rang, colonne)
        }
    }

    private func enregistrer() {
        occupe = true
        erreur = nil
        info = nil
        Task { @MainActor in
            defer { occupe = false }
            do {
                let envoi = plan
                let recu = try await modele.cles.executer(PlanClasseRegles.intention(envoi)) { k in
                    try await modele.client!.enregistrerPlanClasse(envoi.coursId, PlanClasseRegles.corps(envoi), cle: k)
                }
                enregistre = recu
                plan = recu
                info = "Plan enregistré."
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch is CancellationError {
                return
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
