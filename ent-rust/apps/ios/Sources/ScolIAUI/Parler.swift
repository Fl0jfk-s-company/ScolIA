#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// « Je voudrais parler à quelqu'un » (socle 36, SO4), miroir de `Parler.kt` : les numéros d'urgence et la promesse de
/// confidentialité passent avant le formulaire ; aucun motif n'est demandé ; l'élève voit ses demandes, les réponses et ses
/// rendez-vous. Rien en cache hors ligne ; une coupure rejoue la même clé (aucun doublon).
struct EcranParler: View {
    let modele: AppModele
    @State private var version = 0
    @State private var destinataire = "psy"
    @State private var proposes: [String] = []
    @State private var adulte: String?
    @State private var camarade = false
    @State private var message = ""
    @State private var tente = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var resultat: String?
    @State private var boitesDiscretes: [BoiteDiscrete] = []

    var body: some View {
        List {
            Section {
                Text("Si tu es en danger maintenant, appelle d'abord.").font(Academie.police(.headline)).foregroundStyle(.red)
                ForEach(ParlerQuelquun.urgence) { Text("\($0.code) : \($0.libelle)") }
            }
            Section { Text(ParlerQuelquun.confidentialite) }
            if let r = resultat { Section { Text(r).font(Academie.police(.headline)).accessibilityAddTraits(.updatesFrequently) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            SectionEcritureDiscrete(modele: modele, boites: boitesDiscretes)
            Chargeur(modele: modele, cle: "parler-adultes", charger: {
                proposes = (try? await modele.client!.destinatairesSuivi()) ?? []
                return direct((try? await modele.client!.adultesDeConfiance()) ?? [])
            }) { adultes, _ in
                formulaire(adultes)
            }
            Section("Mes demandes") {
                Chargeur(modele: modele, cle: "parler-demandes#\(version)", charger: {
                    direct(ParlerQuelquun.ordonner(try await modele.client!.mesDemandesSuivi()))
                }) { demandes, _ in
                    if demandes.isEmpty { Text("Tu n'as encore rien demandé.") }
                    ForEach(demandes) { d in ligne(d) }
                }
            }
        }
        .navigationTitle("Parler à quelqu'un")
        .masqueSiCapture()
        .task { @MainActor in boitesDiscretes = (try? await modele.client!.boitesDiscretes()) ?? [] }
    }

    @ViewBuilder
    private func formulaire(_ adultes: [AdulteProposable]) -> some View {
        let e = ParlerQuelquun.erreur(destinataire: destinataire, adulteChoisi: adulte != nil, message: message)
        let choix = ParlerQuelquun.destinatairesProposes(avecAdultes: !adultes.isEmpty, proposes: proposes)
        Section("À qui veux-tu parler ?") {
            Picker("Destinataire", selection: $destinataire) {
                ForEach(choix) { Text($0.libelle).tag($0.code) }
            }
            .onAppear {
                if !choix.contains(where: { $0.code == destinataire }), let premier = choix.first { destinataire = premier.code }
            }
            if destinataire == "adulte_confiance" {
                Picker("Adulte de confiance", selection: $adulte) {
                    Text("Choisis un adulte").tag(String?.none)
                    ForEach(adultes) { Text($0.nom).tag(Optional($0.agentId)) }
                }
            }
            Toggle("C'est pour un camarade (pas besoin de donner son nom)", isOn: $camarade)
            TextField("Un mot, si tu veux (facultatif)", text: $message, axis: .vertical).lineLimit(3...10)
            if tente, let e { Text(e).foregroundStyle(.red) }
            Button("Envoyer") {
                tente = true
                if e == nil { Task { await envoyer() } }
            }
            .disabled(envoi)
        }
    }

    private func ligne(_ d: MaDemande) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(ParlerQuelquun.titre(d)).font(Academie.police(.headline))
            Text(ParlerQuelquun.statut(d)).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
            ForEach(d.reponses, id: \.le) { Text("« \($0.texte) »") }
            ForEach(d.rendezVous) { r in
                Text(ParlerQuelquun.libelleRdv(r))
                if ParlerQuelquun.repondable(r) {
                    HStack {
                        Button("Je confirme") { Task { await repondre(r, accepter: true) } }
                        Button("Ça ne me convient pas") { Task { await repondre(r, accepter: false) } }
                    }
                    .buttonStyle(.bordered)
                }
            }
        }
        .accessibilityElement(children: .contain)
    }

    @MainActor
    private func envoyer() async {
        let corps = ParlerQuelquun.corps(destinataire: destinataire, adulteId: adulte, pourCamarade: camarade, message: message)
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(ParlerQuelquun.intention(corps)) { (k: String) async throws -> CreeSuivi in
                try await modele.client!.faireDemandeSuivi(corps, cle: k)
            }
            resultat = "Ta demande est envoyée. Tu verras ici quand elle sera lue et la réponse."
            message = ""; camarade = false; tente = false; version += 1
        } catch { gerer(error) }
    }

    @MainActor
    private func repondre(_ r: RdvEleve, accepter: Bool) async {
        erreur = nil
        do {
            _ = try await modele.cles.executer("suivi-rdv:\(r.id):\(accepter ? "oui" : "non")") { (k: String) async throws -> Bool in
                try await modele.client!.repondreRdvSuivi(r.id, accepter: accepter, cle: k)
                return true
            }
            version += 1
        } catch { gerer(error) }
    }

    @MainActor
    private func gerer(_ e: Error) {
        switch e {
        case ErreurApi.nonAuthentifie: modele.sessionPerdue()
        case ErreurApi.appliTropAncienne(let m): modele.miseAJourRequise = m
        case ErreurApi.horsLigne: erreur = "Pas de réseau : ta demande n'est pas partie. Réessaie, elle ne sera pas envoyée deux fois."
        default: erreur = e.localizedDescription
        }
    }
}

/// Écran du module (registre).
let ecranParler = EcranDeclare(.parler) { EcranParler(modele: $0.modele) }
#endif
