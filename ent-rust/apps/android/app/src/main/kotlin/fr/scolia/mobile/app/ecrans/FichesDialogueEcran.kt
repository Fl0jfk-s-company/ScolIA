package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.ActiviteCourante
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.BuildConfig
import fr.scolia.mobile.app.securite.PasskeyAndroid
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.ApiClient
import fr.scolia.mobile.core.DepotDialogueBody
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FicheDialogue
import fr.scolia.mobile.core.FichesDialogue
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PreuveDialogue
import fr.scolia.mobile.core.ReponseQuestionDialogueBody
import fr.scolia.mobile.core.VoeuDialogueBody
import fr.scolia.mobile.core.avisEleveDialogue
import fr.scolia.mobile.core.confirmerVoeuxDialogue
import fr.scolia.mobile.core.deposerVoeuxDialogue
import fr.scolia.mobile.core.ficheDialogue
import fr.scolia.mobile.core.mesFichesDialogue
import fr.scolia.mobile.core.preuveDialogue
import fr.scolia.mobile.core.repondreDecisionDialogue
import fr.scolia.mobile.core.retirerAppelDialogue
import kotlinx.coroutines.launch

/** Les fiches de dialogue d'un élève (ou de tous les enfants) : liste, puis une fiche ouverte à la place. */
@Composable
fun FichesDialogueSection(modele: AppModele) {
    val client = modele.client!!
    var ouverte by remember { mutableStateOf<String?>(null) }
    var version by remember { mutableIntStateOf(0) }
    Titre("Fiches de dialogue")
    val id = ouverte
    if (id == null) {
        Chargeur("fiches-dialogue-$version", modele::sessionPerdue, {
            val liste = try {
                client.mesFichesDialogue()
            } catch (e: ErreurApi.Interdit) {
                emptyList()
            } catch (e: ErreurApi.Introuvable) {
                emptyList()
            }
            Lecture(liste, false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucune fiche de dialogue pour le moment.")
            liste.forEach { f ->
                Ligne("${f.elevePrenom} · ${f.campagne}", f.prochaineAction, droite = if (f.aFaire) "À faire" else FichesDialogue.statut(f.statut))
                OutlinedButton(onClick = { ouverte = f.id }, modifier = Modifier.heightIn(min = 48.dp).testTag("fiche-ouvrir-${f.id}")) { Text("Ouvrir la fiche") }
            }
        }
    } else {
        OutlinedButton(onClick = { ouverte = null; version++ }, modifier = Modifier.heightIn(min = 48.dp).testTag("fiche-retour")) { Text("Retour aux fiches") }
        Chargeur("fiche-dialogue-$id-$version", modele::sessionPerdue, { Lecture(client.ficheDialogue(id), false, System.currentTimeMillis()) }) { f, _ ->
            Fiche(modele, f) { version++ }
        }
    }
}

/** Envoi d'une écriture : une seule à la fois, erreur dite, clé d'idempotence par intention. */
private class EnvoiFiche(val enCours: Boolean, val erreur: String?, val lancer: (String, suspend (String) -> Unit) -> Unit)

@Composable
private fun rememberEnvoiFiche(modele: AppModele, apres: () -> Unit): EnvoiFiche {
    val portee = rememberCoroutineScope()
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    return EnvoiFiche(envoi, erreur) { intention, action ->
        if (!envoi) {
            envoi = true
            erreur = null
            portee.launch {
                try {
                    modele.cles.executer(intention) { cle -> action(cle) }
                    apres()
                } catch (x: kotlinx.coroutines.CancellationException) {
                    throw x
                } catch (x: Exception) {
                    when (x) {
                        is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
                        is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(x.message)
                        is ErreurApi.HorsLigne -> erreur = "Pas de réseau : rien n'est parti. Réessayez, l'envoi ne sera pas fait deux fois."
                        else -> erreur = x.message
                    }
                } finally {
                    envoi = false
                }
            }
        }
    }
}

@Composable
private fun Fiche(modele: AppModele, f: FicheDialogue, apres: () -> Unit) {
    val client = modele.client!!
    val envoi = rememberEnvoiFiche(modele, apres)
    Text("${f.eleveNom} · ${f.campagne}", style = MaterialTheme.typography.titleMedium)
    Text(FichesDialogue.statut(f.statut), style = MaterialTheme.typography.titleSmall)
    Text(f.prochaineAction)
    MessageErreur(envoi.erreur)

    f.actions.deposer?.let { etape -> Saisie(modele, f, etape, envoi) }

    f.depots.reversed().forEach { d ->
        HorizontalDivider()
        Text("${FichesDialogue.etape(d.etape)} : signé par ${d.signataire} le ${dateFr(d.deposeLe)}", style = MaterialTheme.typography.titleSmall)
        d.voeux.forEach { v ->
            Ligne("${v.rang}. ${v.destination}", (listOfNotNull(v.etablissementSouhaite) + v.reponses).joinToString(" — ").ifBlank { null })
        }
        d.commentaire?.let { Text("Commentaire : $it") }
    }

    if (f.actions.confirmer) {
        var motif by remember { mutableStateOf("") }
        Text("L'autre responsable a déposé ces vœux.", style = MaterialTheme.typography.titleSmall)
        OutlinedTextField(motif, { motif = it }, label = { Text("Motif en cas de désaccord") }, modifier = Modifier.fillMaxWidth().testTag("fiche-desaccord"))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = { envoi.lancer("fiche-accord:${f.id}:oui") { client.confirmerVoeuxDialogue(f.id, true, null, it) } }, enabled = !envoi.enCours, modifier = Modifier.heightIn(min = 48.dp).testTag("fiche-confirmer")) { Text("Je confirme") }
            OutlinedButton(onClick = { envoi.lancer("fiche-accord:${f.id}:non:$motif") { client.confirmerVoeuxDialogue(f.id, false, motif, it) } }, enabled = !envoi.enCours, modifier = Modifier.heightIn(min = 48.dp).testTag("fiche-refuser-voeux")) { Text("Je ne suis pas d'accord") }
        }
    }

    if (f.actions.avisEleve) {
        var texte by remember { mutableStateOf(f.avisEleve ?: "") }
        OutlinedTextField(texte, { texte = it }, label = { Text("Ce que tu souhaites, toi (facultatif)") }, modifier = Modifier.fillMaxWidth().testTag("fiche-avis-eleve"))
        Button(onClick = { envoi.lancer("fiche-avis:${f.id}:$texte") { client.avisEleveDialogue(f.id, texte, it) } }, enabled = !envoi.enCours, modifier = Modifier.heightIn(min = 48.dp).testTag("fiche-avis-envoyer")) { Text("Enregistrer mon avis") }
    } else {
        f.avisEleve?.let { Text("Avis de l'élève : $it") }
    }

    if (f.avis.isNotEmpty()) {
        HorizontalDivider()
        Text("Avis du conseil de classe", style = MaterialTheme.typography.titleSmall)
        f.avis.forEach { a ->
            Ligne(a.destination, listOfNotNull(if (a.moment == "provisoire") "Avis provisoire" else "Proposition", a.options, a.motif).joinToString(" — "), droite = FichesDialogue.avis(a.avis))
        }
    }

    f.decision?.let { d ->
        HorizontalDivider()
        Text("Décision d'orientation : ${d.destination}", style = MaterialTheme.typography.titleSmall)
        d.motivation?.let { Text("Motivation : $it") }
        Text("Réponse attendue avant le ${dateFr(d.limiteReponse)}.")
        d.reponse?.let {
            Text(
                when (it) {
                    "accepte" -> "Décision acceptée."
                    "refuse" -> "Décision refusée."
                    else -> "Décision définitive : la direction a constaté l'absence de réponse."
                },
            )
        }
        if (f.actions.repondreDecision) {
            var motif by remember { mutableStateOf("") }
            var sur by remember { mutableStateOf(false) }
            Button(onClick = { envoi.lancer("fiche-decision:${f.id}:oui") { client.repondreDecisionDialogue(f.id, true, null, it, preuve(client, f, "accepter")) } }, enabled = !envoi.enCours, modifier = Modifier.heightIn(min = 48.dp).testTag("fiche-accepter")) { Text("J'accepte la décision") }
            OutlinedButton(onClick = { sur = !sur }, enabled = !envoi.enCours, modifier = Modifier.heightIn(min = 48.dp).testTag("fiche-contester")) { Text("Je refuse et je fais appel") }
            if (sur) {
                Text("Refuser ouvre un appel devant la commission.")
                OutlinedTextField(motif, { motif = it }, label = { Text("Motif du refus") }, modifier = Modifier.fillMaxWidth().testTag("fiche-motif-refus"))
                Button(onClick = { envoi.lancer("fiche-decision:${f.id}:non:$motif") { client.repondreDecisionDialogue(f.id, false, motif, it, preuve(client, f, "contester")) } }, enabled = !envoi.enCours && motif.isNotBlank(), modifier = Modifier.heightIn(min = 48.dp).testTag("fiche-refuser")) { Text("Confirmer mon refus") }
            }
        }
    }

    f.appel?.let { a ->
        HorizontalDivider()
        Text("Appel : ${FichesDialogue.appel(a.etat)}", style = MaterialTheme.typography.titleSmall)
        Text(f.procedureAppel)
        a.commission?.let { c -> Text("Commission : $c" + (a.commissionLe?.let { " le ${dateFr(it)}" } ?: "")) }
        a.issue?.let { Text(if (it == "reformee") "Issue : décision réformée (${a.destination ?: ""})" else "Issue : décision maintenue") }
        a.observations?.let { Text("Observations : $it") }
        if (f.actions.retirerAppel) {
            OutlinedButton(onClick = { envoi.lancer("fiche-appel-retrait:${f.id}") { client.retirerAppelDialogue(f.id, it, preuve(client, f, "retirer")) } }, enabled = !envoi.enCours, modifier = Modifier.heightIn(min = 48.dp).testTag("fiche-retirer-appel")) { Text("Retirer mon appel") }
        }
    }
}

/** La passkey est redemandée à chaque geste sur une décision, quand la campagne l'exige. */
private suspend fun preuve(client: ApiClient, f: FicheDialogue, geste: String): PreuveDialogue? =
    if (f.actions.preuvePasskey) client.preuveDialogue(f.id, geste, PasskeyAndroid(ActiviteCourante::exiger), BuildConfig.DOMAINE_SCOLIA) else null

@Composable
private fun Saisie(modele: AppModele, f: FicheDialogue, etape: String, envoi: EnvoiFiche) {
    val client = modele.client!!
    val n = minOf(f.destinations.size, FichesDialogue.VOEUX_MAX)
    val precedents = f.depots.lastOrNull()?.voeux.orEmpty()
    var voeux by remember(f.id) { mutableStateOf(List<String?>(n) { precedents.getOrNull(it)?.destinationId }) }
    var cases by remember(f.id) { mutableStateOf(setOf<Pair<Int, String>>()) }
    var textes by remember(f.id) { mutableStateOf(mapOf<Pair<Int, String>, String>()) }
    var commentaire by remember(f.id) { mutableStateOf("") }

    HorizontalDivider()
    Text(FichesDialogue.etape(etape), style = MaterialTheme.typography.titleSmall)
    Text("Classez vos vœux, du préféré au moins préféré. Un nouvel envoi remplace le précédent.")
    repeat(n) { i ->
        Text("Vœu ${i + 1}", style = MaterialTheme.typography.labelLarge)
        f.destinations.forEach { d ->
            FilterChip(
                selected = voeux[i] == d.id,
                onClick = { voeux = voeux.toMutableList().also { it[i] = if (it[i] == d.id) null else d.id } },
                label = { Text(d.libelle) },
                modifier = Modifier.heightIn(min = 48.dp).testTag("voeu-$i-${d.id}"),
            )
        }
        voeux[i]?.let { choisie ->
            FichesDialogue.questionsPour(f.questions, choisie).forEach { q ->
                if (q.nature == "texte") {
                    OutlinedTextField(textes[i to q.id] ?: "", { textes = textes + ((i to q.id) to it) }, label = { Text(q.libelle) }, modifier = Modifier.fillMaxWidth())
                } else {
                    Text("${q.libelle} (${q.minChoix} à ${q.maxChoix})")
                    q.choix.forEach { c ->
                        FilterChip(
                            selected = (i to c.id) in cases,
                            onClick = { cases = if ((i to c.id) in cases) cases - (i to c.id) else cases + (i to c.id) },
                            label = { Text(c.libelle) },
                            modifier = Modifier.heightIn(min = 48.dp),
                        )
                    }
                }
            }
        }
    }
    OutlinedTextField(commentaire, { commentaire = it }, label = { Text("Commentaire (facultatif)") }, modifier = Modifier.fillMaxWidth())
    Text("L'envoi est signé avec l'identité de votre compte.")
    Button(
        onClick = {
            val liste = voeux.mapIndexedNotNull { i, d ->
                d?.let { destination ->
                    val reponses = FichesDialogue.questionsPour(f.questions, destination).mapNotNull { q ->
                        val choisis = q.choix.filter { (i to it.id) in cases }.map { it.id }
                        val texte = textes[i to q.id]?.trim()?.takeIf { it.isNotEmpty() }
                        if (choisis.isEmpty() && texte == null) null else ReponseQuestionDialogueBody(q.id, choisis, texte)
                    }
                    VoeuDialogueBody(destination, null, reponses)
                }
            }
            val corps = DepotDialogueBody(etape, liste, commentaire.trim().ifEmpty { null }, "")
            envoi.lancer("fiche-voeux:${f.id}:${corps.hashCode()}") { client.deposerVoeuxDialogue(f.id, corps, it) }
        },
        enabled = !envoi.enCours && FichesDialogue.saisieValide(voeux),
        modifier = Modifier.heightIn(min = 48.dp).testTag("fiche-signer"),
    ) { Text("Signer et envoyer") }
}
