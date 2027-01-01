package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.foundation.layout.heightIn
import androidx.activity.compose.BackHandler
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.InstanceMobile
import fr.scolia.mobile.core.Instances
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MandatMobile
import fr.scolia.mobile.core.mesSeances
import fr.scolia.mobile.core.octetsPieceSeance
import fr.scolia.mobile.core.PieceSeanceMobile
import fr.scolia.mobile.core.accepterCandidature
import fr.scolia.mobile.core.mesElections
import fr.scolia.mobile.core.mesScrutins
import fr.scolia.mobile.core.meporterCandidat
import fr.scolia.mobile.core.MonScrutinMobile
import fr.scolia.mobile.core.MonElectionMobile
import fr.scolia.mobile.core.MaSeanceMobile
import fr.scolia.mobile.core.anneeCouranteInstances
import fr.scolia.mobile.core.compositionInstance
import fr.scolia.mobile.core.instancesDeLAnnee
import fr.scolia.mobile.core.mesMandatsInstances
import androidx.compose.material3.TextButton
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import kotlinx.coroutines.launch
import fr.scolia.mobile.core.AnnuaireElusMobile
import fr.scolia.mobile.core.CHOIX_VOTE_SEANCE
import fr.scolia.mobile.core.EspaceRepMobile
import fr.scolia.mobile.core.LIMITE_VOTE_SECRET
import fr.scolia.mobile.core.VoteSeanceMobile
import fr.scolia.mobile.core.ecrireAuxRepresentants
import fr.scolia.mobile.core.espaceRepresentants
import fr.scolia.mobile.core.mesVotesSeance
import fr.scolia.mobile.core.repondreAuFil
import fr.scolia.mobile.core.voterEnSeance
import fr.scolia.mobile.core.MesAccordsMobile
import fr.scolia.mobile.core.MesProjetsMobile
import fr.scolia.mobile.core.annuaireElus
import fr.scolia.mobile.core.mesAccordsAssociations
import fr.scolia.mobile.core.mesProjetsEleves
import fr.scolia.mobile.core.poserAccordAssociation
import java.time.LocalDate

// Instances et vie démocratique (socle 46), lecture seule : mes mandats, instances de l'année et état de leur composition. Aucune
// saisie ici : tout ce qui écrit (instances, mandats, scrutins des délégués) reste sur le web (D-003). 403 et 404 sans oracle.

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private suspend fun <T> sansOracle(vide: T, lire: suspend () -> T): T = try {
    lire()
} catch (e: ErreurApi.Interdit) {
    vide
} catch (e: ErreurApi.Introuvable) {
    vide
}

@Composable
fun EcranInstances(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Instances")
        VotesEnSeance(modele)
        MesElectionsEtSeances(modele)
        Text("Mes mandats", style = MaterialTheme.typography.titleSmall)
        Chargeur("instances-mes-mandats", modele::sessionPerdue, { directe(sansOracle<List<MandatMobile>>(emptyList()) { client.mesMandatsInstances() }) }) { liste, _ ->
            if (liste.isEmpty()) Text("Vous ne siégez dans aucune instance en ce moment.")
            liste.forEach { m -> Ligne(m.instanceLibelle, Instances.libelleMandat(m)) }
        }
        Text("Instances de l'année", style = MaterialTheme.typography.titleSmall)
        Chargeur("instances-annee", modele::sessionPerdue, {
            directe(
                sansOracle<List<InstanceMobile>>(emptyList()) {
                    val annee = client.anneeCouranteInstances()
                    if (annee == null) emptyList() else client.instancesDeLAnnee(annee.anneeId)
                },
            )
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucune instance pour l'année courante.")
            liste.forEach { i -> UneInstance(modele, i) }
        }
    }
}

@Composable
private fun UneInstance(modele: AppModele, i: InstanceMobile) {
    val client = modele.client!!
    Chargeur("instances-composition-${i.id}", modele::sessionPerdue, {
        directe(
            try {
                client.compositionInstance(i.id, LocalDate.now().toString())
            } catch (e: ErreurApi.Interdit) {
                null
            } catch (e: ErreurApi.Introuvable) {
                null
            },
        )
    }) { c, _ ->
        Ligne(i.libelle, "depuis le ${dateFr(i.du)}", droite = c?.let { Instances.libelleComposition(it) })
    }
}

@Composable
fun EcranMesInstances(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes instances")
        VotesEnSeance(modele)
        MesElectionsEtSeances(modele)
        RepresentantsParents(modele)
        ElusAccordsEtProjets(modele)
    }
}

/** Absent tant que le vote sur tablette est éteint ou qu'aucun vote ne me concerne. */
@Composable
private fun VotesEnSeance(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    Chargeur("instances-votes-$version", modele::sessionPerdue, { directe(sansOracle(VoteSeanceMobile(false)) { client.mesVotesSeance() }) }) { r, _ ->
        if (r.actif && r.scrutins.isNotEmpty()) {
            Text("Votes en séance", style = MaterialTheme.typography.titleSmall)
            message?.let { Text(it) }
            r.scrutins.forEach { s ->
                Ligne(s.intitule, "${s.instanceLibelle} : ${s.votants} voix sur ${s.attendus}" + if (s.secret) ", vote secret" else "")
                if (s.secret) Text(LIMITE_VOTE_SECRET)
                if (s.mesVoix > 0) {
                    Text("Il vous reste ${s.mesVoix} voix à exprimer.")
                    CHOIX_VOTE_SEANCE.forEach { (code, libelle) ->
                        TextButton(onClick = {
                            portee.launch {
                                message = try {
                                    client.voterEnSeance(s.id, code)
                                    "Voix enregistrée."
                                } catch (e: ErreurApi) {
                                    "Vote impossible."
                                }
                                version++
                            }
                        }) { Text(libelle) }
                    }
                }
            }
        }
    }
}

@Composable
private fun RepresentantsParents(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    var sujet by remember { mutableStateOf("") }
    var texte by remember { mutableStateOf("") }
    var reponse by remember { mutableStateOf("") }
    fun envoyer(action: suspend () -> Unit) {
        portee.launch {
            message = try {
                action()
                sujet = ""
                texte = ""
                reponse = ""
                version++
                "Envoyé."
            } catch (e: ErreurApi) {
                "Envoi impossible."
            }
        }
    }
    Text("Représentants des parents", style = MaterialTheme.typography.titleSmall)
    message?.let { Text(it) }
    Chargeur("instances-representants-$version", modele::sessionPerdue, { directe(sansOracle(EspaceRepMobile()) { client.espaceRepresentants() }) }) { r, _ ->
        r.publications.forEach { p ->
            Ligne(p.titre, "${p.auteur}, ${p.destinataire}")
            Text(p.texte)
        }
        r.fils.forEach { f ->
            Ligne(f.sujet, f.destinataire)
            f.messages.forEach { m -> Text("${if (m.deMoi) "Vous" else m.auteur} : ${m.texte}") }
            if (reponse.isNotBlank()) TextButton(onClick = { envoyer { client.repondreAuFil(f.id, reponse) } }) { Text("Envoyer ma réponse ici") }
        }
        if (r.fils.isNotEmpty()) OutlinedTextField(reponse, { reponse = it }, label = { Text("Ma réponse") })
        if (r.destinations.isNotEmpty()) {
            OutlinedTextField(sujet, { sujet = it }, label = { Text("Sujet") })
            OutlinedTextField(texte, { texte = it }, label = { Text("Message") })
            r.destinations.forEach { d ->
                TextButton(
                    onClick = { envoyer { client.ecrireAuxRepresentants(d.classeId, sujet, texte) } },
                    enabled = sujet.isNotBlank() && texte.isNotBlank(),
                ) { Text("Écrire à : ${d.libelle}") }
            }
        }
        if (r.destinations.isEmpty() && r.fils.isEmpty() && r.publications.isEmpty()) Text("Aucun représentant à joindre pour le moment.")
    }
}

@Composable
private fun ElusAccordsEtProjets(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    Text("Mes projets (CVL, CVC)", style = MaterialTheme.typography.titleSmall)
    Chargeur("instances-mes-projets", modele::sessionPerdue, { directe(sansOracle(MesProjetsMobile()) { client.mesProjetsEleves() }) }) { r, _ ->
        if (r.projets.isEmpty()) Text("Aucun projet. Un élu au CVL ou au CVC dépose un projet depuis le web.")
        r.projets.forEach { p -> Ligne(p.titre, p.reponse?.let { "Réponse : $it" } ?: p.instanceLibelle) }
    }
    Text("Mes accords", style = MaterialTheme.typography.titleSmall)
    message?.let { Text(it) }
    Chargeur("instances-mes-accords-$version", modele::sessionPerdue, { directe(sansOracle(MesAccordsMobile(false)) { client.mesAccordsAssociations() }) }) { r, _ ->
        if (!r.concerne) Text("Les accords concernent les responsables d'élèves.")
        if (r.accords.isNotEmpty()) Text("Avec votre accord, votre nom, votre adresse postale et votre courriel figurent sur la liste remise à l'association. Vous pouvez le retirer à tout moment ; une liste déjà remise n'est pas reprise.")
        r.accords.forEach { x ->
            Ligne(x.nom, if (x.accorde) "Accord donné" else "Pas d'accord")
            TextButton(onClick = {
                portee.launch {
                    message = try {
                        client.poserAccordAssociation(x.associationId, !x.accorde)
                        version++
                        null
                    } catch (e: ErreurApi) {
                        "Enregistrement impossible."
                    }
                }
            }) { Text(if (x.accorde) "Retirer mon accord" else "Donner mon accord") }
        }
    }
    Text("Annuaire des élus", style = MaterialTheme.typography.titleSmall)
    Chargeur("instances-annuaire", modele::sessionPerdue, { directe(sansOracle(AnnuaireElusMobile()) { client.annuaireElus() }) }) { r, _ ->
        if (r.elus.isEmpty()) Text("Aucun élu en cours de mandat.")
        r.elus.forEach { e -> Ligne(e.nom, listOfNotNull(e.instanceLibelle, e.collegeLibelle, e.classe).joinToString(", ")) }
        r.associations.forEach { x -> Ligne(x.nom, x.contactPublic ?: "Association de parents") }
    }
}

@Composable
private fun MesElectionsEtSeances(modele: AppModele) {
    val client = modele.client!!
    Text("Mes élections", style = MaterialTheme.typography.titleSmall)
    val portee = rememberCoroutineScope()
    var version by remember { mutableStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    erreur?.let { Text(it) }
    Chargeur("instances-mes-elections-$version", modele::sessionPerdue, { directe(sansOracle<List<MonElectionMobile>>(emptyList()) { client.mesElections() }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Vous n'êtes électeur d'aucune élection en cours.")
        liste.forEach { m ->
            Ligne(m.election.libelle, "Scrutin du ${dateFr(m.election.dateScrutin)}", droite = Instances.libelleEtatElection(m.election.etat))
            m.listes.forEach { l -> Text("${l.libelle} : ${l.candidats.joinToString { it.nom }}") }
            if (m.elus.isNotEmpty()) Text("Élus : ${m.elus.joinToString { it.nom }}")
            if (m.accordAttendu) TextButton(modifier = Modifier.heightIn(min = 48.dp), onClick = {
                portee.launch {
                    erreur = try {
                        client.accepterCandidature(m.election.id)
                        version++
                        null
                    } catch (e: ErreurApi) {
                        "Enregistrement impossible."
                    }
                }
            }) { Text("J'accepte ma candidature") }
        }
    }
    Chargeur("instances-mes-scrutins-$version", modele::sessionPerdue, { directe(sansOracle<List<MonScrutinMobile>>(emptyList()) { client.mesScrutins() }) }) { liste, _ ->
        if (liste.isNotEmpty()) Text("Délégués de classe", style = MaterialTheme.typography.titleSmall)
        liste.forEach { s ->
            Ligne(s.classe, "Scrutin du ${dateFr(s.dateScrutin)}", droite = if (s.candidat) "Candidat" else "")
            if (s.candidatureOuverte) TextButton(modifier = Modifier.heightIn(min = 48.dp), onClick = {
                portee.launch {
                    erreur = try {
                        client.meporterCandidat(s.id)
                        version++
                        null
                    } catch (e: ErreurApi) {
                        "Enregistrement impossible."
                    }
                }
            }) { Text("Je me porte candidat") }
        }
    }
    Text("Mes séances", style = MaterialTheme.typography.titleSmall)
    var piece by remember { mutableStateOf<PieceSeanceMobile?>(null) }
    piece?.let { p ->
        BackHandler { piece = null }
        Visionneuse(modele, p.id, p.intitule, p.mime.orEmpty(), "Retour aux séances", { client.octetsPieceSeance(p.id) }) { piece = null }
        return
    }
    Chargeur("instances-mes-seances", modele::sessionPerdue, { directe(sansOracle<List<MaSeanceMobile>>(emptyList()) { client.mesSeances() }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucune convocation en cours.")
        liste.forEach { d ->
            Ligne("${d.seance.instanceLibelle} n° ${d.seance.numero}", "${dateFr(d.seance.dateSeance)} à ${d.seance.heure}")
            d.points.forEach { Text(Instances.libellePoint(it)) }
            d.pieces.forEach { p -> TextButton(onClick = { piece = p }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Lire : ${p.intitule}") } }
            d.pvTexte?.let { texte ->
                Text(Instances.titrePv(d.seance.pvEtat), style = MaterialTheme.typography.labelLarge)
                Text(texte)
            }
        }
    }
}
