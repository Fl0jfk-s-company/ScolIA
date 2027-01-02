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
            // Renouvellement de rentrée (socle 18, FO8) : reprendre en un geste, après relecture, ce qui était accordé l'an dernier.
            Chargeur(modele: modele, cle: "renouvellement#\(version)", charger: {
                direct(try await modele.client!.planRenouvellement())
            }) { plan, _ in
                if let m = plan.campagne?.message { Text(m) }
                if Renouvellement.aRenouveler(plan) > 0 {
                    Section("À reprendre pour la rentrée") {
                        ForEach(plan.sujets) { s in
                            ForEach(s.accords) { a in
                                NavigationLink {
                                    ReprendreAccord(modele: modele, s: s, a: a) { version += 1 }
                                } label: {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text("\(a.libelle) · \(s.prenom)").font(Academie.police(.headline))
                                        Text("Reprendre mes choix de l'an dernier").font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                                    }
                                    .accessibilityElement(children: .combine)
                                }
                            }
                        }
                    }
                }
            }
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
                                    Text(a.libelle).font(Academie.police(.headline))
                                    ForEach(a.usages) { u in
                                        Text("\(u.libelle) : \(Autorisations.libelleUsage(u))").font(Academie.police(.subheadline)).foregroundStyle(.secondary)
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
    @State private var annonce: String?
    @State private var langue: String

    init(modele: AppModele, s: MesAccordsSujet, a: MonAccord, fini: @escaping () -> Void) {
        self.modele = modele; self.s = s; self.a = a; self.fini = fini
        _choix = State(initialValue: Autorisations.choixInitial(a))
        _langue = State(initialValue: Autorisations.langueInitiale(a))
    }

    var body: some View {
        Form {
            if let r = resultat {
                Section { Text(r).font(Academie.police(.headline)).accessibilityAddTraits(.updatesFrequently) }
            } else {
                Section { Text("Pour \(s.prenom)") }
                if a.texteProvisoire {
                    Text("Ce texte est provisoire : l'établissement doit encore le confirmer.").foregroundStyle(.red)
                }
                if !a.traductions.isEmpty {
                    Picker("Langue du texte", selection: $langue) {
                        ForEach(["fr"] + a.traductions.map(\.langue), id: \.self) { Text(Autorisations.nomLangue($0)).tag($0) }
                    }
                }
                if !a.texte.isEmpty { Section { Text(Autorisations.texte(a, langue: langue)) } }
                // Le français fait foi : il reste toujours affiché sous la traduction.
                if langue != "fr" { Section("Texte français (il fait foi)") { Text(a.texte) } }
                Section {
                    ForEach(a.usages) { u in
                        Toggle(isOn: Binding(get: { choix[u.code] == true }, set: { choix[u.code] = $0 })) {
                            VStack(alignment: .leading) {
                                Text(u.libelle)
                                Text(libelle(choix[u.code])).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                            }
                        }
                        .disabled(envoi)
                    }
                }
                Section {
                    if let m = annonce { Text(m) }
                    if let e = erreur { MessageErreur(texte: e) }
                    Button(Autorisations.seSigne(a) ? "Signer mon choix" : "Enregistrer mon choix") { confirmer = true }
                        .disabled(envoi || !Autorisations.complet(a, choix) || !Autorisations.modifie(a, choix))
                    if Autorisations.retraitPossible(a) {
                        Button("Retirer mon accord", role: .destructive) { retirer = true }.disabled(envoi)
                    }
                }
                // FRM-119 et FRM-282 : prévenir l'établissement sans changer la réponse.
                Section {
                    BoutonEnvoi(modele: modele, id: "accord-signaler-erreur", libelle: "Signaler une erreur",
                                intention: "accord-signaler:erreur:\(a.objetCode):\(s.eleveId ?? "")", fait: "Erreur signalée à l'établissement.") { k in
                        try await modele.client!.signalerAccord(a.objetCode, eleveId: s.eleveId, nature: "erreur", cle: k)
                    }
                    BoutonEnvoi(modele: modele, id: "accord-signaler-refus", libelle: "Faire respecter mon refus",
                                intention: "accord-signaler:refus:\(a.objetCode):\(s.eleveId ?? "")", fait: "L'établissement est prévenu de votre refus.") { k in
                        try await modele.client!.signalerAccord(a.objetCode, eleveId: s.eleveId, nature: "refus", cle: k)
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
            } else if Autorisations.seSigne(a) {
                // Sans clé d'idempotence : le serveur reprend la même demande, et la réponse change une fois signé.
                let d = try await modele.client!.preparerSignatureAccord(Autorisations.corps(a, eleveId: s.eleveId, choix))
                if !d.enregistree {
                    guard d.signee, let id = d.demandeId else {
                        annonce = Autorisations.aSigner
                        return
                    }
                    _ = try await modele.client!.conclureSignatureAccord(id)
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

/// Reprise des choix de l'an dernier (socle 18, FO8) : la famille voit le texte en vigueur et celui de l'an dernier, confirme
/// qu'elle a lu, puis reprend en un geste ce qu'elle avait accordé. Un usage nouveau ou un refus n'est jamais repris.
private struct ReprendreAccord: View {
    let modele: AppModele
    let s: SujetRenouvellement
    let a: AccordRenouvellement
    let fini: () -> Void
    @State private var lu = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var resultat: String?

    var body: some View {
        Form {
            if let r = resultat {
                Section { Text(r).font(Academie.police(.headline)).accessibilityAddTraits(.updatesFrequently) }
            } else {
                Section { Text("Pour \(s.prenom)") }
                if a.texteProvisoire {
                    Text("Ce texte est provisoire : l'établissement doit encore le confirmer.").foregroundStyle(.red)
                }
                Section("Texte en vigueur (version \(a.versionCourante))") { Text(a.texte) }
                if let t = a.textePrecedent {
                    Section("Texte de l'an dernier (version \(a.versionPrecedente ?? 0))") { Text(t) }
                }
                Section {
                    ForEach(a.usages) { u in
                        HStack {
                            Text(u.libelle)
                            Spacer()
                            Text(Renouvellement.libelleStatut(u.statut)).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                        }
                        .accessibilityElement(children: .combine)
                    }
                    Text("Les points nouveaux ne sont jamais repris : décidez-les à part.").font(Academie.police(.footnote)).foregroundStyle(.secondary)
                }
                Section {
                    Toggle(Renouvellement.confirmation, isOn: $lu).disabled(envoi)
                    if let e = erreur { MessageErreur(texte: e) }
                    Button("Reprendre mes choix de l'an dernier") { Task { await lancer() } }
                        .disabled(envoi || !lu || Renouvellement.usagesAReprendre(a).isEmpty)
                }
            }
        }
        .navigationTitle(a.libelle)
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
    }

    @MainActor
    private func lancer() async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let c = Renouvellement.corps(a, eleveId: s.eleveId)
            _ = try await modele.cles.executer(Renouvellement.intention(c)) { (k: String) async throws -> MaDecision in
                try await modele.client!.reprendreChoix(c, cle: k)
            }
            resultat = Renouvellement.resultat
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
