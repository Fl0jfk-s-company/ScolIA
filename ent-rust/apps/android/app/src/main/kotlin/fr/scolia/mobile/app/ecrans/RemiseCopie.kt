package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.RemiseCopie
import fr.scolia.mobile.core.RemiseLue
import fr.scolia.mobile.core.agendaRemises
import fr.scolia.mobile.core.demanderDelai
import fr.scolia.mobile.core.deposerCopie
import fr.scolia.mobile.core.enregistrerBrouillon
import fr.scolia.mobile.core.remise
import kotlinx.coroutines.launch
import java.time.LocalDate

/** Déclaration de l'écran « Mes rendus » (une ligne dans [RegistreEcrans]). */
val ecranRemiseCopie = EcranDeclare(RemiseCopie.MODULE) { m, _, _ -> EcranRemiseCopie(m) }

/**
 * « Mes rendus » (cahier de textes, socle 20, lot C5) : les travaux à rendre en ligne, puis pour chacun la réponse à
 * rédiger (brouillon), le dépôt après confirmation avec son accusé, le retour du professeur et la demande de délai.
 * Les fichiers et photos de copie se déposent sur le web.
 */
@Composable
fun EcranRemiseCopie(modele: AppModele) {
    val client = modele.client!!
    var ouvert by remember { mutableStateOf<String?>(null) }
    val travail = ouvert
    if (travail != null) {
        DetailRemise(modele, travail) { ouvert = null }
        return
    }
    val (du, au) = remember { RemiseCopie.periode(LocalDate.now()) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes rendus")
        Chargeur(du, modele::sessionPerdue, { Lecture(client.agendaRemises(du, au), false, System.currentTimeMillis()) }) { agenda, _ ->
            val liste = RemiseCopie.aRendre(agenda)
            if (liste.isEmpty()) Text("Aucun travail à rendre en ligne pour le moment.")
            liste.forEach { l ->
                Ligne(l.titre, RemiseCopie.detail(l), modifier = Modifier.testTag("rendu-${l.id}"))
                OutlinedButton(onClick = { ouvert = l.id }, modifier = Modifier.heightIn(min = 48.dp).testTag("rendu-ouvrir-${l.id}")) { Text("Ouvrir") }
                HorizontalDivider()
            }
        }
    }
}

private enum class GesteRemise { DEPOT, DELAI }

@Composable
private fun DetailRemise(modele: AppModele, travailId: String, retour: () -> Unit) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var texte by remember(version) { mutableStateOf<String?>(null) }
    var commentaire by remember(version) { mutableStateOf<String?>(null) }
    var geste by remember { mutableStateOf<GesteRemise?>(null) }
    var message by remember { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    suspend fun executer(bloc: suspend () -> Unit) {
        envoi = true
        erreur = null
        try {
            bloc()
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: ErreurApi.HorsLigne) {
            erreur = RemiseCopie.MESSAGE_COUPURE
        } catch (e: Exception) {
            erreur = e.message ?: "Le geste n'a pas pu être enregistré."
        } finally {
            envoi = false
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp).testTag("rendu-retour")) { Text("‹ Mes rendus") }
        resultat?.let { Text(it, modifier = Modifier.testTag("rendu-resultat")) }
        Chargeur("$travailId-$version", modele::sessionPerdue, { Lecture(client.remise(travailId), false, System.currentTimeMillis()) }) { r, _ ->
            val t = texte ?: RemiseCopie.texteInitial(r)
            val c = commentaire ?: RemiseCopie.commentaireInitial(r)
            val erreurTexte = RemiseCopie.erreurTexte(t)
            Titre(r.titre)
            Text(RemiseCopie.echeance(r), style = MaterialTheme.typography.bodyLarge)
            Text("${RemiseCopie.libelleStatut(r.statut)} · ${RemiseCopie.libelleEtat(r.etat)}", style = MaterialTheme.typography.bodyMedium)
            r.depots.forEach { a -> Text(RemiseCopie.accuse(a), style = MaterialTheme.typography.bodySmall, modifier = Modifier.testTag("accuse-${a.numero}")) }
            r.retour?.let { ret ->
                Text("Retour du professeur", style = MaterialTheme.typography.titleMedium)
                RemiseCopie.note(ret)?.let { Text(it, style = MaterialTheme.typography.titleSmall) }
                if (ret.commentaire.isNotBlank()) Text(ret.commentaire)
                ret.criteres.forEach { Text("${it.libelle} : ${RemiseCopie.libelleNiveau(it.niveau)}", style = MaterialTheme.typography.bodySmall) }
            }
            r.demandeDelai?.let { Text(RemiseCopie.libelleDelai(it), style = MaterialTheme.typography.bodyMedium) }
            if (r.remiseParGroupe) Text("Ce travail se rend en groupe : le dépôt se fait sur le site de l'établissement.", style = MaterialTheme.typography.bodySmall)
            if (r.peutDeposer && !r.remiseParGroupe) {
                OutlinedTextField(
                    t, { texte = it },
                    label = { Text("Votre réponse") },
                    supportingText = { Text(if (tente) erreurTexte ?: "" else "${t.trim().length}/${RemiseCopie.TEXTE_MAX}") },
                    isError = tente && erreurTexte != null,
                    minLines = 4,
                    modifier = Modifier.fillMaxWidth().testTag("rendu-texte"),
                )
                OutlinedTextField(
                    c, { commentaire = it },
                    label = { Text("Un mot pour le professeur (facultatif)") },
                    isError = RemiseCopie.erreurCommentaire(c) != null,
                    modifier = Modifier.fillMaxWidth().testTag("rendu-commentaire"),
                )
                Text("Les fichiers et photos de copie se déposent sur le site de l'établissement.", style = MaterialTheme.typography.bodySmall)
                if (RemiseCopie.brouillonPossible(r)) {
                    OutlinedButton(
                        enabled = !envoi,
                        modifier = Modifier.heightIn(min = 48.dp).testTag("rendu-brouillon"),
                        onClick = {
                            val corps = RemiseCopie.corps(t, c, pourDepot = false) ?: return@OutlinedButton
                            portee.launch {
                                executer {
                                    modele.cles.executer(RemiseCopie.intentionBrouillon(travailId, corps), famille = RemiseCopie.famille(travailId)) { k -> client.enregistrerBrouillon(travailId, corps, k) }
                                    resultat = "Brouillon enregistré. Il n'est pas encore déposé."
                                }
                            }
                        },
                    ) { Text("Enregistrer le brouillon") }
                }
                Button(
                    enabled = !envoi,
                    modifier = Modifier.heightIn(min = 48.dp).testTag("rendu-deposer"),
                    onClick = { tente = true; if (RemiseCopie.corps(t, c, pourDepot = true) != null) { geste = GesteRemise.DEPOT; erreur = null } },
                ) { Text("Déposer") }
            } else if (!r.peutDeposer) {
                Text(r.raisonFermeture ?: "Le dépôt n'est pas ouvert.", modifier = Modifier.testTag("rendu-ferme"))
            }
            if (r.demandeDelai == null || r.demandeDelai?.etat != "ouverte") {
                TextButton(onClick = { geste = GesteRemise.DELAI; message = ""; erreur = null }, modifier = Modifier.heightIn(min = 48.dp).testTag("rendu-delai")) { Text("Demander un délai") }
            }
            MessageErreur(if (geste == null) erreur else null)

            val g = geste
            if (g != null) {
                val erreurMessage = RemiseCopie.erreurDelai(message)
                AlertDialog(
                    properties = DIALOGUE_SECURISE,
                    onDismissRequest = { if (!envoi) geste = null },
                    title = { Text(if (g == GesteRemise.DEPOT) "Déposer ma réponse" else "Demander un délai") },
                    text = {
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            if (g == GesteRemise.DEPOT) {
                                Text(RemiseCopie.confirmationDepot(r))
                            } else {
                                OutlinedTextField(
                                    message, { message = it },
                                    label = { Text("Pourquoi ? (facultatif)") },
                                    isError = erreurMessage != null,
                                    supportingText = { Text(erreurMessage ?: "") },
                                    modifier = Modifier.fillMaxWidth().testTag("delai-message"),
                                )
                                Text("Le professeur répondra ici.", style = MaterialTheme.typography.bodySmall)
                            }
                            MessageErreur(erreur)
                        }
                    },
                    confirmButton = {
                        TextButton(
                            enabled = !envoi,
                            modifier = Modifier.heightIn(min = 48.dp).testTag("rendu-confirmer"),
                            onClick = {
                                portee.launch {
                                    executer {
                                        if (g == GesteRemise.DEPOT) {
                                            val corps = RemiseCopie.corps(t, c, pourDepot = true) ?: return@executer
                                            val a = modele.cles.executer(RemiseCopie.intentionDepot(travailId, corps), famille = RemiseCopie.famille(travailId)) { k -> client.deposerCopie(travailId, corps, k) }
                                            resultat = RemiseCopie.accuse(a) + "."
                                        } else {
                                            if (erreurMessage != null) return@executer
                                            modele.cles.executer(RemiseCopie.intentionDelai(travailId, message), famille = RemiseCopie.famille(travailId)) { k -> client.demanderDelai(travailId, message, k) }
                                            resultat = "Demande de délai envoyée."
                                        }
                                        geste = null
                                        texte = null
                                        commentaire = null
                                        version++
                                    }
                                }
                            },
                        ) { Text(if (g == GesteRemise.DEPOT) "Déposer" else "Envoyer") }
                    },
                    dismissButton = { TextButton(enabled = !envoi, onClick = { geste = null }) { Text("Annuler") } },
                )
            }
        }
    }
}
