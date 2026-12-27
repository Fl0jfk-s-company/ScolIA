#if os(iOS)
import ScolIACore
import SwiftUI

/// Exclusion de cours, punition et incident depuis une ligne d'appel (discipline, socle 13, lot D11), miroir de
/// `SanctionsAppel.kt` (écran Android). Le professeur choisit un geste, remplit le strict nécessaire, confirme. Le serveur
/// juge et son refus s'affiche tel quel. Rien n'est gardé hors ligne ni en brouillon.
struct BoutonSanctions: View {
    let modele: AppModele
    let appelId: String
    let eleveId: String
    let nom: String
    let punit: Bool
    let incident: Bool
    @State private var ouvert = false

    var body: some View {
        Button("Sanction ou incident") { ouvert = true }
            .buttonStyle(.borderless)
            .accessibilityIdentifier("sanctions-\(eleveId)")
            .sheet(isPresented: $ouvert) {
                FormulaireSanction(modele: modele, appelId: appelId, eleveId: eleveId, nom: nom, punit: punit, incident: incident) { ouvert = false }
            }
    }
}

private enum GesteSanction: Identifiable {
    case exclure, punir, incident
    var id: Int { hashValue }
}

private struct FormulaireSanction: View {
    let modele: AppModele
    let appelId: String
    let eleveId: String
    let nom: String
    let punit: Bool
    let incident: Bool
    let fermer: () -> Void
    @State private var geste: GesteSanction?
    @State private var motif = ""
    @State private var travail = ""
    @State private var accompagne = "seul"
    @State private var type: String?
    @State private var types: [TypePunition] = []
    @State private var gravite = "ordinaire"
    @State private var role = "auteur_presume"
    @State private var faits = ""
    /// L'heure du fait est figée à l'ouverture du formulaire : un nouvel essai renvoie la même requête.
    @State private var instant = Date()
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var fait: String?

    private var typeChoisi: TypePunition? { types.first { $0.id == type } }
    private var exclusion: ExclusionCoursBody? { SanctionsAppel.exclusion(eleveId: eleveId, motif: motif, travail: travail, accompagnePar: accompagne) }
    private var punition: DonnerPunitionBody? { SanctionsAppel.punition(typeId: type, eleveId: eleveId, motif: motif, travail: travail, dureeMinutes: typeChoisi?.dureeDefautMinutes, travailObligatoire: SanctionsAppel.travailObligatoire(typeChoisi)) }
    private var declaration: DeclarerIncidentBody? { SanctionsAppel.incident(eleveId: eleveId, role: role, gravite: gravite, faits: faits, maintenant: instant) }
    private var valide: Bool {
        switch geste {
        case .exclure: return exclusion != nil
        case .punir: return punition != nil
        case .incident: return declaration != nil
        case nil: return false
        }
    }
    private var question: String {
        switch geste {
        case .exclure: return SanctionsAppel.questionExclusion(nom)
        case .punir: return SanctionsAppel.questionPunition(nom, typeChoisi?.libelle ?? "…")
        case .incident: return SanctionsAppel.questionIncident(nom)
        case nil: return nom
        }
    }

    var body: some View {
        NavigationStack {
            Form {
                if let f = fait {
                    Section { Text(f) }
                } else if geste == nil {
                    Section(nom) {
                        if punit {
                            Button("Exclure du cours") { geste = .exclure }
                            Button("Donner une punition") { geste = .punir }
                        }
                        if incident { Button("Déclarer un incident") { instant = Date(); geste = .incident } }
                    }
                } else {
                    if geste == .punir {
                        Section("Type de punition") {
                            if types.isEmpty { Text("Aucun type disponible.").font(Academie.police(.footnote)) }
                            Picker("Type", selection: $type) {
                                Text("Choisir").tag(String?.none)
                                ForEach(types) { Text($0.libelle).tag(Optional($0.id)) }
                            }
                        }
                    }
                    if geste == .incident {
                        Section {
                            Picker("Rôle de l'élève", selection: $role) {
                                ForEach(SanctionsAppel.roles, id: \.self) { Text(SanctionsAppel.libelleRole($0)).tag($0) }
                            }
                            Picker("Gravité", selection: $gravite) {
                                ForEach(SanctionsAppel.gravites, id: \.self) { Text(SanctionsAppel.libelleGravite($0)).tag($0) }
                            }
                        }
                        Section("Faits constatés (internes)") {
                            TextField("Ce qui s'est passé", text: $faits, axis: .vertical).lineLimit(3...8)
                            Text(SanctionsAppel.avertissementIncident).font(Academie.police(.footnote))
                        }
                    } else {
                        Section("Motif écrit pour la famille") {
                            TextField("Motif", text: $motif, axis: .vertical).lineLimit(2...5)
                            Text("\(motif.trimmingCharacters(in: .whitespacesAndNewlines).count)/\(SanctionsAppel.maxMotif)").font(Academie.police(.footnote))
                            Text(SanctionsAppel.avertissementMotif).font(Academie.police(.footnote))
                        }
                        Section(geste == .exclure || SanctionsAppel.travailObligatoire(typeChoisi) ? "Travail à faire (obligatoire)" : "Travail à faire (facultatif)") {
                            TextField("Travail", text: $travail, axis: .vertical).lineLimit(2...5)
                        }
                    }
                    if geste == .exclure {
                        Section("Comment rejoint-il la vie scolaire ?") {
                            Picker("Accompagnement", selection: $accompagne) {
                                ForEach(SanctionsAppel.accompagnements, id: \.self) { Text(SanctionsAppel.libelleAccompagnement($0)).tag($0) }
                            }
                        }
                    }
                    if let e = erreur { Section { MessageErreur(texte: e) } }
                }
            }
            .navigationTitle(fait != nil ? "Enregistré" : "Sanction ou incident")
            .navigationBarTitleDisplayMode(.inline)
            .masqueSiCapture()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    if fait != nil { Button("Fermer") { fermer() } }
                    else if geste != nil { Button("Retour") { geste = nil; erreur = nil }.disabled(envoi) }
                    else { Button("Annuler") { fermer() } }
                }
                if fait == nil, geste != nil {
                    ToolbarItem(placement: .confirmationAction) { Button("Confirmer") { confirmer = true }.disabled(envoi || !valide) }
                }
            }
            .confirmationDialog(question, isPresented: $confirmer, titleVisibility: .visible) {
                Button("Confirmer") { Task { await envoyer() } }
                Button("Annuler", role: .cancel) {}
            }
            .task(id: geste) {
                if geste == .punir, types.isEmpty {
                    types = SanctionsAppel.types((try? await modele.client!.typesPunition()) ?? [])
                }
            }
        }
    }

    @MainActor
    private func envoyer() async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            switch geste {
            case .exclure:
                guard let b = exclusion else { return }
                let p = try await modele.cles.executer(SanctionsAppel.intentionExclusion(appelId, b)) { (k: String) in try await modele.client!.exclureDuCours(appelId, b, cle: k) }
                fait = SanctionsAppel.infoExclusion(nom, p)
                modele.exclusionsNonTransmises[eleveId] = nil
            case .punir:
                guard let b = punition else { return }
                let l = try await modele.cles.executer(SanctionsAppel.intentionPunition(b)) { (k: String) in try await modele.client!.donnerPunition(b, cle: k) }
                if let p = l.first { fait = SanctionsAppel.infoPunition(nom, p) } else { fait = "Punition donnée à \(nom)." }
            case .incident:
                guard let b = declaration else { return }
                let i = try await modele.cles.executer(SanctionsAppel.intentionIncident(b)) { (k: String) in try await modele.client!.declarerIncident(b, cle: k) }
                fait = SanctionsAppel.infoIncident(i)
            case nil:
                return
            }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            if geste == .exclure && ExclusionRepli.nonTransmise(error) {
                modele.exclusionsNonTransmises[eleveId] = nom
                erreur = ExclusionRepli.consigne
            } else if case .horsLigne? = error as? ErreurApi {
                erreur = SanctionsAppel.messageCoupure
            } else {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
