#if os(iOS)
import ScolIACore
import SwiftUI

let ecranSupport = EcranDeclare(.support) { EcranSupport(modele: $0.modele, passkey: $0.me.passkeyCount > 0) }

/// Accorder ou couper l'accès de l'équipe, suivre ses demandes, en ouvrir une.
struct EcranSupport: View {
    let modele: AppModele
    let passkey: Bool
    @State private var message: String?
    @State private var erreur: String?
    @State private var envoi = false
    @State private var mdp: [String: String] = [:]
    @State private var reponses: [String: String] = [:]
    @State private var categorie = "panne"
    @State private var gravite = "genant"
    @State private var objet = ""
    @State private var texte = ""

    var body: some View {
        List {
            if let e = erreur { MessageErreur(texte: e) }
            if let m = message { Text(m) }
            Section { Text(Support.promesse).font(.footnote) }
            Chargeur(modele: modele, cle: "support", charger: {
                Lecture(valeur: try await modele.client!.support(), horsLigne: false, horodatage: Date())
            }) { v, recharger in contenu(v, recharger) }
        }
    }

    @ViewBuilder private func contenu(_ v: VueSupport, _ recharger: @escaping () -> Void) -> some View {
        let autorisations = Support.trier(v.autorisations ?? [])
        if !autorisations.isEmpty {
            Section("Accès de l'équipe") {
                ForEach(autorisations.prefix(20)) { a in autorisation(a, v.peutAutoriser ?? false, recharger) }
            }
        }
        let urgences = v.urgences ?? []
        if !urgences.isEmpty {
            Section("Accès d'urgence") {
                ForEach(Array(urgences.enumerated()), id: \.offset) { _, u in
                    Text("Le \(ParlerQuelquun.dateHeure(u.le ?? "")), par \(u.intervenant ?? "") : \(u.motif ?? "")")
                }
            }
        }
        Section("Demandes") {
            if (v.demandes ?? []).isEmpty { Text("Aucune demande.") }
            ForEach(v.demandes ?? []) { d in demande(d, recharger) }
        }
        Section {
            Picker("De quoi s'agit-il ?", selection: $categorie) { ForEach(Support.categories, id: \.code) { Text($0.libelle).tag($0.code) } }
            Picker("Est-ce gênant ?", selection: $gravite) { ForEach(Support.gravites, id: \.code) { Text($0.libelle).tag($0.code) } }
            TextField("En quelques mots", text: $objet)
            TextField("Ce qui se passe", text: $texte, axis: .vertical)
            Button("Envoyer la demande") { ouvrir(recharger) }.disabled(envoi || !Support.valide(objet, texte))
        } header: { Text("Nouvelle demande") } footer: { Text(Support.sansNom) }
    }

    private func autorisation(_ a: AutorisationSupport, _ peut: Bool, _ recharger: @escaping () -> Void) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("\(a.intervenant ?? "") (équipe ScolIA)").font(.headline)
            Text(Support.etatAutorisation(a))
            Text("Demande n° \(a.demandeNumero ?? 0) : \(a.demandeObjet ?? "")").font(.caption)
            Text("Pourquoi : \(a.motif ?? "")")
            ForEach(Support.portee(a), id: \.self) { Text($0).font(.subheadline) }
            ForEach(Array(Support.rapport(a).enumerated()), id: \.offset) { _, l in Text(l).font(.caption) }
            if peut, a.etat == "demandee" {
                decision(a, recharger)
            }
            if peut, a.etat == "accordee" {
                Button("Couper l'accès maintenant", role: .destructive) {
                    agir(Support.coupe) { try await modele.client!.couperAutorisationSupport(a.id); recharger() }
                }.buttonStyle(.borderedProminent).disabled(envoi)
            }
        }
    }

    @ViewBuilder private func decision(_ a: AutorisationSupport, _ recharger: @escaping () -> Void) -> some View {
        if passkey {
            Button("Accorder avec ma passkey") {
                accorder(a.id, recharger) {
                    try await modele.client!.confirmerParPasskey(PasskeyApple(), rpId: LecteurRattachement.domaineScolia)
                }
            }.buttonStyle(.borderedProminent).disabled(envoi)
        }
        SecureField(passkey ? "Ou mon mot de passe" : "Mon mot de passe", text: Binding(get: { mdp[a.id] ?? "" }, set: { mdp[a.id] = $0 }))
            .textContentType(.password)
        Button("Accorder l'accès") {
            let saisi = mdp[a.id] ?? ""
            mdp[a.id] = nil
            accorder(a.id, recharger) { saisi }
        }.buttonStyle(.bordered).disabled(envoi || (mdp[a.id] ?? "").isEmpty)
        Button("Refuser", role: .destructive) {
            agir(Support.refuse) {
                try await modele.client!.deciderAutorisationSupport(a.id, DeciderAutorisationSupport(accorder: false))
                recharger()
            }
        }.buttonStyle(.bordered).disabled(envoi)
    }

    private func accorder(_ id: String, _ recharger: @escaping () -> Void, _ preuve: @escaping @MainActor () async throws -> String) {
        agir(Support.accorde) {
            let p = try await preuve()
            try await modele.client!.deciderAutorisationSupport(id, DeciderAutorisationSupport(accorder: true, motDePasse: p))
            recharger()
        }
    }

    private func demande(_ d: DemandeSupport, _ recharger: @escaping () -> Void) -> some View {
        DisclosureGroup {
            ForEach(Array((d.messages ?? []).enumerated()), id: \.offset) { _, m in
                VStack(alignment: .leading) {
                    Text("\(m.auteur ?? "")\((m.editeur ?? false) ? " (équipe ScolIA)" : ""), \(ParlerQuelquun.dateHeure(m.le ?? ""))").font(.caption)
                    Text(m.texte ?? "")
                }
            }
            if Support.ouverte(d) {
                TextField("Répondre", text: Binding(get: { reponses[d.id] ?? "" }, set: { reponses[d.id] = $0 }), axis: .vertical)
                Button("Envoyer") { ecrire(d, recharger) }
                    .disabled(envoi || (reponses[d.id] ?? "").trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                Button("C'est réglé, clore") {
                    agir("Demande close.") { try await modele.client!.changerDemandeSupport(d.id, "close"); recharger() }
                }.disabled(envoi)
            } else {
                Button("Rouvrir") {
                    agir("Demande rouverte.") { try await modele.client!.changerDemandeSupport(d.id, "ouverte"); recharger() }
                }.disabled(envoi)
            }
        } label: {
            VStack(alignment: .leading) {
                Text("n° \(d.numero ?? 0) : \(d.objet ?? "")")
                Text(Support.etat(d.etat) + (d.prisePar.map { " · \($0)" } ?? "") + ((d.enRetard ?? false) ? " · réponse en retard" : "")).font(.caption)
            }
        }
    }

    private func ecrire(_ d: DemandeSupport, _ recharger: @escaping () -> Void) {
        let t = String((reponses[d.id] ?? "").trimmingCharacters(in: .whitespacesAndNewlines).prefix(Support.texteMax))
        agir("Message envoyé.") {
            try await modele.cles.executer("support-ecrire:\(d.id):\(d.messages?.count ?? 0):\(t)") { (k: String) async throws -> Void in
                try await modele.client!.ecrireDemandeSupport(d.id, t, cle: k)
            }
            reponses[d.id] = nil
            recharger()
        }
    }

    private func ouvrir(_ recharger: @escaping () -> Void) {
        let corps = OuvrirDemandeSupport(categorie: categorie, gravite: gravite, objet: objet.trimmingCharacters(in: .whitespacesAndNewlines),
                                         texte: texte.trimmingCharacters(in: .whitespacesAndNewlines))
        agir("Demande envoyée à l'équipe ScolIA.") {
            _ = try await modele.cles.executer("support-ouvrir:\(corps)") { (k: String) async throws -> Int in
                try await modele.client!.ouvrirDemandeSupport(corps, cle: k)
            }
            objet = ""
            texte = ""
            recharger()
        }
    }

    private func agir(_ ok: String, _ bloc: @escaping @MainActor () async throws -> Void) {
        envoi = true
        Task { @MainActor in
            defer { envoi = false }
            erreur = nil
            message = nil
            do {
                try await bloc()
                message = ok
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                if !(error is CancellationError) { erreur = error.localizedDescription }
            }
        }
    }
}
#endif
