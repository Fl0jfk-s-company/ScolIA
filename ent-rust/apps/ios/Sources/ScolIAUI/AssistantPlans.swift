#if os(iOS)
import ScolIACore
import SwiftUI

private func frais<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Mes enchaînements en cours, et en commencer un.
struct PlansAssistantVue: View {
    let modele: AppModele
    let ouvrir: (String) -> Void
    @State private var erreur: String?
    @State private var envoi = false
    @State private var etapes: [String] = []

    var body: some View {
        Section(PlansIa.titre) {
            Text(PlansIa.explication).font(Academie.police(.footnote))
            ForEach(Array(etapes.enumerated()), id: \.offset) { i, c in
                Text("Étape \(i + 1) : \(PlansIa.libelleAction(c))").accessibilityIdentifier("ia-plan-etape-\(i + 1)")
            }
            Button("Ajouter un message") { etapes.append(PlansIa.commande) }
                .disabled(etapes.count >= PlansIa.maximum).frame(minHeight: 44).accessibilityIdentifier("ia-plan-ajouter-message")
            Chargeur(modele: modele, cle: "ia-droits-plan", charger: { frais(try await modele.client!.mesDroits()) }) { d, _ in
                if AbsenceAnnoncee.ouverte(d) {
                    Button("Ajouter une absence annoncée") { etapes.append(AbsenceAnnoncee.commande) }
                        .disabled(etapes.count >= PlansIa.maximum).frame(minHeight: 44).accessibilityIdentifier("ia-plan-ajouter-absence")
                }
            }
            if !etapes.isEmpty {
                Button("Retirer la dernière étape") { etapes.removeLast() }.frame(minHeight: 44).accessibilityIdentifier("ia-plan-retirer")
            }
            Button("Commencer (2 à 5 étapes)") {
                envoi = true; erreur = nil
                let choisies = etapes
                Task {
                    let (p, e) = await ecrire(modele, "ia-plan:\(choisies.joined(separator: ","))") { k in try await modele.client!.creerPlanIa(choisies, cle: k) }
                    envoi = false; erreur = e
                    if let p { etapes = []; ouvrir(p.id) }
                }
            }
            .disabled(envoi || etapes.count < PlansIa.minimum).frame(minHeight: 44).accessibilityIdentifier("ia-plan-creer")
            if let erreur { Text(erreur).foregroundStyle(.red).accessibilityIdentifier("ia-erreur") }
        }
        Chargeur(modele: modele, cle: "ia-plans", charger: { frais(try await modele.client!.plansIa()) }) { l, _ in
            Section("En cours") {
                if l.isEmpty { Text("Aucun enchaînement en cours.") }
                ForEach(l) { p in
                    Button(PlansIa.avancement(p)) { ouvrir(p.id) }.frame(minHeight: 44).accessibilityIdentifier("ia-plan-\(p.id)")
                }
            }
        }
    }
}

/// Un enchaînement : les étapes, la carte à confirmer ou le message à préparer.
struct PlanAssistantVue: View {
    let modele: AppModele
    let id: String
    let ouvrirCarte: (String) -> Void
    @State private var version = 0
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        Chargeur(modele: modele, cle: "ia-plan-\(id)-\(version)", charger: { frais(try await modele.client!.planIa(id)) }) { p, _ in
            Section(PlansIa.titre) {
                ForEach(p.etapes, id: \.rang) { e in
                    Ligne(titre: "Étape \(e.rang) : \(PlansIa.libelleAction(e.commandeCode))", droite: PlansIa.libelleEtape(e.etat))
                }
            }
            if let c = PlansIa.courante(p) {
                if let carte = c.brouillonId {
                    Section {
                        Button("Ouvrir la carte de l'étape \(c.rang)") { ouvrirCarte(carte) }.frame(minHeight: 44).accessibilityIdentifier("ia-plan-carte")
                    }
                } else if c.commandeCode == AbsenceAnnoncee.commande {
                    AbsenceVue(modele: modele, etape: (id, c.rang), ouvrirCarte: ouvrirCarte)
                } else {
                    PreparerEtapeVue(modele: modele, plan: id, rang: c.rang, ouvrirCarte: ouvrirCarte)
                }
                Section {
                    Button("Arrêter l'enchaînement", role: .destructive) { arreter(c.rang) }.disabled(envoi).frame(minHeight: 44).accessibilityIdentifier("ia-plan-arreter")
                    if let erreur { Text(erreur).foregroundStyle(.red).accessibilityIdentifier("ia-erreur") }
                }
            } else {
                Section { Text("Terminé : \(PlansIa.avancement(p)).").accessibilityIdentifier("ia-plan-termine") }
            }
        }
    }

    private func arreter(_ rang: Int) {
        envoi = true; erreur = nil
        Task {
            let (_, e) = await ecrire(modele, "ia-plan-arret:\(id):\(rang)") { k in try await modele.client!.arreterPlanIa(id, rang: rang, cle: k) }
            envoi = false; erreur = e; version += 1
        }
    }
}

private struct PreparerEtapeVue: View {
    let modele: AppModele
    let plan: String
    let rang: Int
    let ouvrirCarte: (String) -> Void
    @State private var fil: String?
    @State private var saisie = ""
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        let texte = AssistantIa.texteValide(saisie)
        Chargeur(modele: modele, cle: "ia-plan-fils", charger: { frais(Array(try await modele.client!.fils().prefix(30))) }) { l, _ in
            Section("Étape \(rang) : la conversation") {
                if l.isEmpty { Text("Aucun fil de messagerie à répondre.") }
                ForEach(l) { f in
                    Button {
                        fil = f.id
                    } label: {
                        Ligne(titre: f.sujet, detail: f.eleveLabel, droite: f.id == fil ? "choisi" : nil)
                    }
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("ia-plan-fil-\(f.id)")
                }
            }
        }
        Section("Votre message") {
            TextField("Votre message", text: $saisie, axis: .vertical)
                .lineLimit(3...8)
                .frame(minHeight: 44)
                .accessibilityIdentifier("ia-plan-texte")
                .onChange(of: saisie) { _, v in
                    if v.count > AssistantIa.texteMax { saisie = String(v.prefix(AssistantIa.texteMax)) }
                }
            BoutonDictee(saisie: $saisie, max: AssistantIa.texteMax)
            Button("Préparer la carte") {
                guard let texte, let f = fil else { return }
                envoi = true; erreur = nil
                Task {
                    let (carte, e) = await ecrire(modele, "ia-plan-etape:\(plan):\(rang):\(f):\(texte.hashValue)") { k in
                        try await modele.client!.preparerEtapeIa(plan, rang: rang, filId: f, texte: texte, cle: k)
                    }
                    envoi = false; erreur = e
                    if let carte { ouvrirCarte(carte) }
                }
            }
            .disabled(texte == nil || fil == nil || envoi).frame(minHeight: 44).accessibilityIdentifier("ia-plan-preparer")
            if let erreur { Text(erreur).foregroundStyle(.red).accessibilityIdentifier("ia-erreur") }
        }
    }
}
#endif
