#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Autorisations et consentements (socle 18), miroir de `Autorisations.kt` : la famille décide, usage par usage, pour chacun
/// de ses enfants, et peut retirer un accord donné. Jamais d'accord par défaut. Le serveur juge tout. Rien en cache hors ligne.
struct EcranAutorisations: View {
    let modele: AppModele
    @State private var version = 0

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "autorisations#\(version)", charger: {
                direct(try await modele.client!.mesAccords())
            }) { sujets, _ in
                let n = Autorisations.aDecider(sujets)
                if n > 0 { Text("\(n) choix à faire.").foregroundStyle(.red) }
                if sujets.allSatisfy({ $0.accords.isEmpty }) { Text("Aucune autorisation à donner.") }
                ForEach(sujets.filter { !$0.accords.isEmpty }) { s in
                    Section(s.prenom) {
                        ForEach(s.accords) { a in
                            NavigationLink {
                                DecisionAccord(modele: modele, s: s, a: a) { version += 1 }
                            } label: {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(a.libelle).font(.headline)
                                    ForEach(a.usages) { u in
                                        Text("\(u.libelle) : \(Autorisations.libelleUsage(u))").font(.subheadline).foregroundStyle(.secondary)
                                    }
                                }
                                .accessibilityElement(children: .combine)
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("Autorisations")
        .masqueSiCapture()
    }
}

private struct DecisionAccord: View {
    let modele: AppModele
    let s: MesAccordsSujet
    let a: MonAccord
    let fini: () -> Void
    @State private var choix: [String: Bool]
    @State private var confirmer = false
    @State private var retirer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var resultat: String?

    init(modele: AppModele, s: MesAccordsSujet, a: MonAccord, fini: @escaping () -> Void) {
        self.modele = modele; self.s = s; self.a = a; self.fini = fini
        _choix = State(initialValue: Autorisations.choixInitial(a))
    }

    var body: some View {
        Form {
            if let r = resultat {
                Section { Text(r).font(.headline).accessibilityAddTraits(.updatesFrequently) }
            } else {
                Section { Text("Pour \(s.prenom)") }
                if a.texteProvisoire {
                    Text("Ce texte est provisoire : l'établissement doit encore le confirmer.").foregroundStyle(.red)
                }
                if !a.texte.isEmpty { Section { Text(a.texte) } }
                Section {
                    ForEach(a.usages) { u in
                        Toggle(isOn: Binding(get: { choix[u.code] == true }, set: { choix[u.code] = $0 })) {
                            VStack(alignment: .leading) {
                                Text(u.libelle)
                                Text(libelle(choix[u.code])).font(.subheadline).foregroundStyle(.secondary)
                            }
                        }
                        .disabled(envoi)
                    }
                }
                Section {
                    if let e = erreur { MessageErreur(texte: e) }
                    Button("Enregistrer mon choix") { confirmer = true }
                        .disabled(envoi || !Autorisations.complet(a, choix) || !Autorisations.modifie(a, choix))
                    if Autorisations.retraitPossible(a) {
                        Button("Retirer mon accord", role: .destructive) { retirer = true }.disabled(envoi)
                    }
                }
            }
        }
        .navigationTitle(a.libelle)
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .confirmationDialog("Enregistrer votre choix ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Enregistrer") { Task { await lancer(retrait: false) } }
        } message: { Text("« \(a.libelle) » pour \(s.prenom). L'établissement en sera informé.") }
        .confirmationDialog("Retirer votre accord ?", isPresented: $retirer, titleVisibility: .visible) {
            Button("Retirer", role: .destructive) { Task { await lancer(retrait: true) } }
        } message: { Text("« \(a.libelle) » pour \(s.prenom). L'établissement en sera informé.") }
    }

    private func libelle(_ c: Bool?) -> String {
        switch c { case .some(true): return "J'autorise"; case .some(false): return "Je n'autorise pas"; case .none: return "Choix à faire" }
    }

    @MainActor
    private func lancer(retrait: Bool) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            if retrait {
                let c = Autorisations.corpsRetrait(a, eleveId: s.eleveId)
                _ = try await modele.cles.executer(Autorisations.intentionRetirer(c)) { (k: String) async throws -> MaDecision in
                    try await modele.client!.retirerAccord(c, cle: k)
                }
            } else {
                let c = Autorisations.corps(a, eleveId: s.eleveId, choix)
                _ = try await modele.cles.executer(Autorisations.intentionDecider(c)) { (k: String) async throws -> MaDecision in
                    try await modele.client!.deciderAccord(c, cle: k)
                }
            }
            resultat = Autorisations.libelleResultat(retrait: retrait)
            fini()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = Autorisations.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
