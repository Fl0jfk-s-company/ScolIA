#if os(iOS)
import ScolIACore
import SwiftUI

/// « Mon espace RH », ouvert depuis « Mon compte » (socle 49, RH-S1) : mes échéances et mes visites, en lecture seule.
/// Réservé au personnel ; quelqu'un qui n'a pas de dossier RH (le serveur répond « introuvable ») voit un message neutre.
/// Jamais mis en cache hors ligne (échéances datées). L'avis d'une visite n'est jamais affiché : le serveur ne l'envoie pas.
struct EcranMonEspaceRh: View {
    let modele: AppModele
    @State private var echeances: [MonEcheance]?
    @State private var visites: [MaVisite] = []
    @State private var sansDossier = false
    @State private var erreur: String?

    var body: some View {
        List {
            if let e = erreur {
                Section { MessageErreur(texte: e) }
            } else if sansDossier {
                Section { Text(PaieMoi.sansDossier) }
            } else if let echeances {
                Section("Mes échéances") {
                    if echeances.isEmpty { Text(PaieMoi.aucuneEcheance).font(.footnote) }
                    ForEach(Array(PaieMoi.trierEcheances(echeances).enumerated()), id: \.offset) { _, e in
                        Ligne(titre: PaieMoi.libelleNature(e.nature),
                              detail: "\(PaieMoi.date(e.le)) · \(PaieMoi.phraseDelai(e.joursRestants))",
                              droite: PaieMoi.libelleNiveau(e.niveau))
                    }
                }
                Section("Mes visites") {
                    if visites.isEmpty { Text(PaieMoi.aucuneVisite).font(.footnote) }
                    ForEach(Array(visites.enumerated()), id: \.offset) { _, v in
                        Ligne(titre: PaieMoi.libelleMotif(v.motif),
                              detail: PaieMoi.detailVisite(v),
                              droite: PaieMoi.libelleEtat(v.etat))
                    }
                    Text(PaieMoi.avisConfidentiel).font(.footnote)
                }
                SectionMesFormations(modele: modele)
                SectionMonIban(modele: modele)
            } else {
                ProgressView().accessibilityLabel("Chargement")
            }
        }
        .navigationTitle("Mon espace RH")
        .task { @MainActor in await charger() }
    }

    @MainActor
    private func charger() async {
        guard let client = modele.client else { return }
        do {
            let e = try await client.paieMesEcheances()
            visites = try await client.paieMesVisites()
            echeances = e
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
            erreur = m
        } catch ErreurApi.introuvable, ErreurApi.interdit {
            sansDossier = true
        } catch {
            if Task.isCancelled || error is CancellationError { return }
            erreur = error.localizedDescription
        }
    }
}

/// « Mes formations obligatoires » : rien à afficher tant que l'établissement n'en exige aucune de moi.
private struct SectionMesFormations: View {
    let modele: AppModele
    @State private var formations: [MaFormationObligatoire] = []

    var body: some View {
        Group {
            if !formations.isEmpty {
                Section("Mes formations obligatoires") {
                    ForEach(Array(formations.enumerated()), id: \.offset) { _, f in
                        Ligne(titre: PaieMoi.libelleFormation(f.typeHabilitation),
                              detail: PaieMoi.phraseFormation(f),
                              droite: PaieMoi.libelleSituation(f.statut))
                    }
                }
            }
        }
        .task { @MainActor in await charger() }
    }

    @MainActor
    private func charger() async {
        guard let client = modele.client else { return }
        do {
            formations = try await client.paieMesObligations()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            formations = []
        }
    }
}

/// « Mon IBAN » : je demande un changement (mot de passe exigé), une autre personne valide ; des masques seulement.
private struct SectionMonIban: View {
    let modele: AppModele
    @State private var ibans: [MonIban] = []
    @State private var saisies: [String: String] = [:]
    @State private var motsDePasse: [String: String] = [:]
    @State private var envoi = false
    @State private var message: String?

    var body: some View {
        Section("Mon IBAN") {
            if let message { Text(message).font(.footnote) }
            ForEach(ibans, id: \.salarieId) { i in
                Text("\(i.employeur) : \(i.ibanMasque ?? "aucun IBAN, votre salaire ne peut pas être viré")")
                if let a = i.enAttenteMasque { Text("En attente de validation : \(a)") }
                if let r = i.dernierRefus { Text("Dernière demande refusée : \(r.replacingOccurrences(of: "_", with: " "))") }
                TextField("Nouvel IBAN", text: Binding(get: { saisies[i.salarieId] ?? "" }, set: { saisies[i.salarieId] = $0 }))
                    .autocorrectionDisabled()
                    .textInputAutocapitalization(.characters)
                SecureField("Votre mot de passe", text: Binding(get: { motsDePasse[i.salarieId] ?? "" }, set: { motsDePasse[i.salarieId] = $0 }))
                    .textContentType(.password)
                Button("Demander un changement") {
                    Task { @MainActor in await demander(i.salarieId) }
                }
                .disabled(envoi || (saisies[i.salarieId] ?? "").isEmpty || (motsDePasse[i.salarieId] ?? "").isEmpty)
            }
        }
        .task { @MainActor in await charger() }
    }

    @MainActor
    private func charger() async {
        guard let client = modele.client else { return }
        do {
            ibans = try await client.paieMesIbans()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.introuvable, ErreurApi.interdit {
            ibans = []
        } catch {
            if Task.isCancelled || error is CancellationError { return }
            message = error.localizedDescription
        }
    }

    @MainActor
    private func demander(_ salarie: String) async {
        guard let client = modele.client else { return }
        let iban = saisies[salarie] ?? ""
        let mdp = motsDePasse[salarie] ?? ""
        motsDePasse[salarie] = ""
        envoi = true
        message = nil
        defer { envoi = false }
        do {
            try await client.paieDemanderMonIban(salarieId: salarie, iban: iban, motDePasse: mdp)
            saisies[salarie] = ""
            message = "Demande envoyée : votre gestionnaire doit la valider."
            await charger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            message = error.localizedDescription
        }
    }
}
#endif
