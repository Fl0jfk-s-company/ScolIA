#if os(iOS)
import ScolIACore
import SwiftUI

// Inclusion (socle 35, IN3), écrans du module « Mesures en classe ». Personnel : marquer une mesure appliquée ou impossible (motif
// codé), suivi du référent (signalements à traiter, mesures jamais lues, synthèse). Famille et élève : signaler une mesure non
// appliquée et relire la réponse. Santé indirecte : lecture à chaque ouverture auprès du serveur (jamais le cache hors ligne),
// aucun rafraîchissement automatique, contenu masqué pendant une recopie d'écran. Le serveur décide de tout.

let ecranInclusionMesures = EcranDeclare(.inclusionMesures) { EcranInclusionMesures(modele: $0.modele, me: $0.me, espace: $0.espace) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// 403 et 404 : pas d'oracle d'existence, une liste vide.
private func lireOuVide<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

/// Exécute une écriture et rend le message d'erreur à afficher (`nil` : réussie, ou session perdue, ou annulée). Partagé par les trois
/// écrans d'inclusion : l'issue d'une coupure est dite incertaine, un refus 403 reste neutre.
@MainActor
func executerInclusion(_ modele: AppModele, coupure: String, _ action: () async throws -> Void) async -> String? {
    do {
        try await action()
        return nil
    } catch ErreurApi.nonAuthentifie {
        modele.sessionPerdue()
        return nil
    } catch ErreurApi.appliTropAncienne(let m) {
        modele.miseAJourRequise = m
        return nil
    } catch ErreurApi.horsLigne {
        return coupure
    } catch ErreurApi.interdit {
        return InclusionMesures.refusGenerique
    } catch is CancellationError {
        return nil
    } catch {
        return error.localizedDescription
    }
}

struct EcranInclusionMesures: View {
    let modele: AppModele
    let me: Me
    let espace: Espace

    var body: some View {
        Group {
            switch espace.profil {
            case .personnel:
                VueMesuresPersonnel(modele: modele)
            case .eleve:
                if let id = me.eleveId { VueMesuresFamille(modele: modele, eleveId: id, famille: false) } else { Text("Compte élève non lié.") }
            case .famille:
                AvecEnfants(modele: modele) { e in VueMesuresFamille(modele: modele, eleveId: e.id, famille: true) }
            }
        }
        .navigationTitle("Mesures en classe")
        .masqueSiCapture()
    }
}

// MARK: - Personnel

private struct DonneesPersonnel {
    let cibles: [CibleApplication]
    let gestion: Bool
}

private struct VueMesuresPersonnel: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "inclusion-mesures-personnel", charger: {
                let c = modele.client!
                let droits = (try? await c.mesDroits()) ?? []
                let gestion = droits.contains { $0.action == InclusionMesures.actionGestion }
                let amenages = try await lireOuVide([EleveAmenage]()) { try await c.mesElevesAmenages() }
                let accompagnes = try await lireOuVide([MonAccompagne]()) { try await c.mesAccompagnes() }
                return direct(DonneesPersonnel(cibles: InclusionMesures.cibles(amenages: amenages, accompagnes: accompagnes), gestion: gestion))
            }) { d, _ in
                Section("Appliquer les mesures") {
                    if d.cibles.isEmpty { Text("Aucun élève avec des mesures à appliquer.") }
                    ForEach(d.cibles) { cible in
                        NavigationLink {
                            EcranApplicationMesures(modele: modele, cible: cible)
                        } label: {
                            Ligne(titre: InclusionMesures.nomComplet(prenom: cible.prenom, nom: cible.nom),
                                  detail: [cible.classe, cible.mesures.map(\.libelle).joined(separator: ", ")].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — "))
                        }
                    }
                }
                if d.gestion {
                    Section("Suivi du référent") {
                        NavigationLink("Signalements, mesures non lues et synthèse") { EcranSuiviReferent(modele: modele) }
                    }
                }
            }
        }
    }
}

/// Marquer, pour un élève, chaque mesure appliquée ou impossible. Une confirmation avant chaque envoi : l'acte est tracé et non effaçable.
private struct EcranApplicationMesures: View {
    let modele: AppModele
    let cible: CibleApplication
    @State private var appliquer: MesureServie?
    @State private var impossible: MesureServie?
    @State private var envoi = false
    @State private var erreur: String?
    @State private var faites: [String: String] = [:]

    var body: some View {
        List {
            Section {
                Text("Indiquez, pour aujourd'hui, si chaque mesure a pu être appliquée. Votre réponse est enregistrée et tracée.").font(.footnote)
            }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section("Mesures") {
                ForEach(cible.mesures, id: \.code) { m in
                    VStack(alignment: .leading, spacing: 6) {
                        Text(m.libelle).font(.headline)
                        if let f = faites[m.code] { Text("Enregistré : \(f)").font(.footnote).foregroundStyle(.secondary) }
                        HStack {
                            Button("Appliquée") { appliquer = m }
                                .buttonStyle(.borderless)
                                .accessibilityLabel("Marquer la mesure \(m.libelle) comme appliquée")
                            Spacer()
                            Button("Impossible") { impossible = m }
                                .buttonStyle(.borderless)
                                .accessibilityLabel("Marquer la mesure \(m.libelle) comme impossible à appliquer")
                        }
                        .disabled(envoi)
                    }
                }
            }
        }
        .confirmationDialog("Confirmer : mesure appliquée ?", isPresented: Binding(get: { appliquer != nil }, set: { if !$0 { appliquer = nil } }),
                            titleVisibility: .visible, presenting: appliquer) { m in
            Button("Confirmer") { noter(m, statut: "appliquee", motif: nil) }
        } message: { m in
            Text("\(m.libelle) pour \(InclusionMesures.nomComplet(prenom: cible.prenom, nom: cible.nom)).")
        }
        .confirmationDialog("Pourquoi la mesure n'a-t-elle pas pu être appliquée ?", isPresented: Binding(get: { impossible != nil }, set: { if !$0 { impossible = nil } }),
                            titleVisibility: .visible, presenting: impossible) { m in
            ForEach(InclusionMesures.motifs, id: \.self) { motif in
                Button(InclusionMesures.libelleMotif(motif)) { noter(m, statut: "impossible", motif: motif) }
            }
        } message: { m in
            Text("\(m.libelle) pour \(InclusionMesures.nomComplet(prenom: cible.prenom, nom: cible.nom)). Ce choix est enregistré.")
        }
        .navigationTitle(InclusionMesures.nomComplet(prenom: cible.prenom, nom: cible.nom))
        .masqueSiCapture()
    }

    private func noter(_ m: MesureServie, statut: String, motif: String?) {
        if let e = InclusionMesures.erreurApplication(statut: statut, motif: motif) { erreur = e; return }
        let corps = InclusionMesures.corpsApplication(eleveId: cible.eleveId, code: m.code, statut: statut, motif: motif)
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionMesures.messageCoupure) {
                try await modele.cles.executer(InclusionMesures.intentionApplication(corps)) { (k: String) async throws -> Void in
                    try await modele.client!.inclusionNoterApplication(corps, cle: k)
                }
                faites[m.code] = InclusionMesures.libelleStatut(statut) + (motif.map { " (\(InclusionMesures.libelleMotif($0)))" } ?? "")
            }
        }
    }
}

// MARK: - Référent

private struct EcranSuiviReferent: View {
    let modele: AppModele
    @State private var version = 0

    var body: some View {
        List {
            Section("Signalements à traiter") {
                Chargeur(modele: modele, cle: "inclusion-signalements#\(version)", charger: {
                    direct(try await lireOuVide([SignalementVue]()) { try await modele.client!.inclusionSignalements() })
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucun signalement en attente.") }
                    ForEach(liste) { s in LigneSignalement(modele: modele, signalement: s, apres: { version += 1 }) }
                }
            }
            Section("Mesures jamais lues") {
                Chargeur(modele: modele, cle: "inclusion-non-lues", charger: {
                    direct(try await lireOuVide([VersionSansLecture]()) { try await modele.client!.inclusionMesuresNonLues() })
                }) { liste, _ in
                    if liste.isEmpty { Text("Toutes les mesures en vigueur ont été lues.") }
                    ForEach(liste) { v in
                        Ligne(titre: InclusionMesures.nomComplet(prenom: v.prenom, nom: v.nom), detail: InclusionMesures.libelleRelance(v),
                              droite: v.aRelancer ? "À relancer" : nil)
                    }
                }
            }
            Section("Application sur 30 jours") {
                Chargeur(modele: modele, cle: "inclusion-synthese-application", charger: {
                    direct(try await lireOuVide([SyntheseApplication]()) { try await modele.client!.inclusionSyntheseApplication() })
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucune application enregistrée.") }
                    ForEach(liste) { s in
                        Ligne(titre: "\(InclusionMesures.nomComplet(prenom: s.prenom, nom: s.nom)) — \(s.libelle)", detail: InclusionMesures.libelleSynthese(s))
                    }
                }
            }
        }
        .navigationTitle("Suivi des mesures")
        .masqueSiCapture()
    }
}

private struct LigneSignalement: View {
    let modele: AppModele
    let signalement: SignalementVue
    let apres: () -> Void
    @State private var choix: String?
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Ligne(titre: "\(InclusionMesures.nomComplet(prenom: signalement.prenom, nom: signalement.nom)) — \(signalement.libelle)",
                  detail: "\(InclusionMesures.libelleOrigine(signalement.origine)) · signalé le \(dateFr(signalement.signaleLe))")
            if let e = erreur { MessageErreur(texte: e) }
            Menu("Répondre") {
                ForEach(InclusionMesures.reponses, id: \.self) { r in
                    Button(InclusionMesures.libelleReponse(r)) { choix = r }
                }
            }
            .buttonStyle(.borderless)
            .disabled(envoi)
            .accessibilityLabel("Répondre au signalement de \(signalement.prenom) \(signalement.nom)")
        }
        .confirmationDialog("Envoyer cette réponse ?", isPresented: Binding(get: { choix != nil }, set: { if !$0 { choix = nil } }),
                            titleVisibility: .visible, presenting: choix) { r in
            Button("Envoyer : \(InclusionMesures.libelleReponse(r))") { repondre(r) }
        } message: { _ in
            Text("La famille ou l'élève verra cette réponse codée, jamais le nom d'un professeur.")
        }
    }

    private func repondre(_ r: String) {
        let corps = ReponseSignalementBody(reponse: r)
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionMesures.messageCoupure) {
                try await modele.cles.executer(InclusionMesures.intentionReponse(signalement.id, corps)) { (k: String) async throws -> Void in
                    try await modele.client!.inclusionTraiterSignalement(signalement.id, corps, cle: k)
                }
                apres()
            }
        }
    }
}

// MARK: - Famille et élève

private struct VueMesuresFamille: View {
    let modele: AppModele
    let eleveId: String
    let famille: Bool
    @State private var version = 0
    @State private var aSignaler: MaMesure?
    @State private var envoi = false
    @State private var erreur: String?
    @State private var confirmation: String?

    var body: some View {
        List {
            if let c = confirmation { Section { Text(c).font(.headline) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section("Les mesures en classe") {
                Chargeur(modele: modele, cle: "inclusion-mes-mesures-\(eleveId)", charger: {
                    direct(try await lireOuVide([MaMesure]()) { try await modele.client!.mesMesures(eleveId) })
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucune mesure à afficher.") }
                    ForEach(liste, id: \.code) { m in
                        VStack(alignment: .leading, spacing: 4) {
                            Ligne(titre: m.libelle, detail: m.explication.isEmpty ? nil : m.explication)
                            Button("Signaler que cette mesure n'est pas appliquée") { aSignaler = m }
                                .buttonStyle(.borderless)
                                .disabled(envoi)
                                .accessibilityLabel("Signaler que la mesure \(m.libelle) n'est pas appliquée")
                        }
                    }
                }
            }
            Section("Mes signalements") {
                Chargeur(modele: modele, cle: "inclusion-mes-signalements#\(version)", charger: {
                    direct(try await lireOuVide([MonSignalement]()) { try await modele.client!.inclusionMesSignalements() })
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucun signalement.") }
                    ForEach(liste) { s in
                        Ligne(titre: s.prenom.isEmpty ? s.libelle : "\(s.prenom) — \(s.libelle)", detail: "Signalé le \(dateFr(s.signaleLe))", droite: InclusionMesures.etatSignalement(s))
                    }
                }
            }
        }
        .confirmationDialog("Envoyer ce signalement ?", isPresented: Binding(get: { aSignaler != nil }, set: { if !$0 { aSignaler = nil } }),
                            titleVisibility: .visible, presenting: aSignaler) { m in
            Button("Signaler") { signaler(m) }
        } message: { m in
            Text("L'établissement saura que la mesure « \(m.libelle) » n'est pas appliquée. Aucun nom de professeur n'est communiqué.")
        }
    }

    private func signaler(_ m: MaMesure) {
        let corps = SignalerBody(eleveId: eleveId, code: m.code)
        envoi = true
        erreur = nil
        confirmation = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionMesures.messageCoupure) {
                _ = try await modele.cles.executer(InclusionMesures.intentionSignalement(corps)) { (k: String) async throws -> CreeBody in
                    try await modele.client!.inclusionSignaler(corps, cle: k)
                }
                confirmation = "Votre signalement est envoyé."
                version += 1
            }
        }
    }
}
#endif
