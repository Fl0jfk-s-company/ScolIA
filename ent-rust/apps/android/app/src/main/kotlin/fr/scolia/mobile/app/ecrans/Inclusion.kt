package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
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
import fr.scolia.mobile.core.DonnerRetourBody
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Inclusion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MaMesure
import fr.scolia.mobile.core.MonAccompagne
import fr.scolia.mobile.core.NoteAccompagnement
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.donnerRetour
import fr.scolia.mobile.core.lireMesures
import fr.scolia.mobile.core.mesAccompagnes
import fr.scolia.mobile.core.mesMesures
import fr.scolia.mobile.core.noterAccompagnement
import fr.scolia.mobile.core.notesAccompagnement
import kotlinx.coroutines.launch

// Inclusion (socle 35, IN10a). Les aménagements et les notes d'accompagnement sont de la santé indirecte : lus **à chaque
// ouverture** auprès du serveur (jamais via le cache hors ligne), aucun rafraîchissement automatique (chaque lecture est
// tracée), texte de note effacé à la fermeture. Le serveur décide de tout ; un 403 se lit « information non disponible ».

private const val INDISPONIBLE = "Information non disponible."

private fun <T> direct(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** 403 et 404 : pas d'oracle d'existence, un message neutre et une liste vide. */
private suspend fun <T> ouvertSinon(vide: T, lire: suspend () -> T): T = try {
    lire()
} catch (e: ErreurApi.Interdit) {
    vide
} catch (e: ErreurApi.Introuvable) {
    vide
}

// ---------- AESH : mes élèves accompagnés ----------

@Composable
fun EcranMesAccompagnes(modele: AppModele) {
    val client = modele.client!!
    var ouvert by remember { mutableStateOf<MonAccompagne?>(null) }
    val actuel = ouvert
    if (actuel != null) {
        DetailAccompagne(modele, actuel) { ouvert = null }
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes élèves")
        Chargeur("mes-accompagnes", modele::sessionPerdue, { direct(ouvertSinon<List<MonAccompagne>>(emptyList()) { client.mesAccompagnes() }) }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun élève accompagné.")
            liste.forEach { a ->
                Ligne("${a.prenom} ${a.nom}", Inclusion.libelleType(a.typeAccompagnement))
                OutlinedButton(onClick = { ouvert = a }, modifier = Modifier.heightIn(min = 48.dp).testTag("accompagne-${a.accompagnementId}")) { Text("Ouvrir") }
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun DetailAccompagne(modele: AppModele, a: MonAccompagne, fermer: () -> Unit) {
    val client = modele.client!!
    var texte by remember { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var version by remember { mutableIntStateOf(0) }
    val portee = rememberCoroutineScope()
    val erreurTexte = Inclusion.erreurNote(texte)

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("${a.prenom} ${a.nom}")
        Text(Inclusion.libelleType(a.typeAccompagnement))
        a.plages.forEach { Text(Inclusion.libellePlage(it)) }
        if (a.mesures.isNotEmpty()) {
            Titre("Mesures à appliquer")
            a.mesures.forEach { Text("• ${it.libelle}") }
        }
        HorizontalDivider(Modifier.padding(vertical = 8.dp))
        Titre("Ajouter une note")
        OutlinedTextField(
            texte, { texte = it.take(Inclusion.NOTE_MAX + 20) },
            label = { Text("Note (${Inclusion.NOTE_MAX} caractères au plus)") },
            isError = tente && erreurTexte != null,
            supportingText = {
                Text(erreurTexte.takeIf { tente } ?: "Décrivez les faits, sans nommer de trouble ni de diagnostic.")
            },
            minLines = 3,
            modifier = Modifier.fillMaxWidth().testTag("note-texte"),
        )
        MessageErreur(erreur)
        Button(
            onClick = {
                tente = true
                if (erreurTexte == null) confirmer = true
            },
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("note-envoyer"),
        ) { Text("Enregistrer la note") }
        if (confirmer) {
            val corps = Inclusion.corpsNote(texte)
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!envoi) confirmer = false },
                title = { Text("Enregistrer cette note ?") },
                text = { Text("Elle sera ajoutée au dossier d'accompagnement de ${a.prenom} ${a.nom}, sans modification possible.") },
                confirmButton = {
                    TextButton(
                        enabled = !envoi,
                        modifier = Modifier.testTag("note-confirmer"),
                        onClick = {
                            envoi = true
                            portee.launch {
                                erreur = null
                                try {
                                    modele.cles.executer(Inclusion.intentionNote(a.accompagnementId, corps)) { k ->
                                        client.noterAccompagnement(a.accompagnementId, corps, k)
                                    }
                                    texte = ""
                                    tente = false
                                    version++
                                } catch (e: ErreurApi.NonAuthentifie) {
                                    modele.sessionPerdue()
                                } catch (e: ErreurApi.AppliTropAncienne) {
                                    MiseAJour.exiger(e.message)
                                } catch (e: kotlinx.coroutines.CancellationException) {
                                    throw e
                                } catch (e: ErreurApi.HorsLigne) {
                                    erreur = Inclusion.MESSAGE_COUPURE_NOTE
                                } catch (e: ErreurApi.Interdit) {
                                    texte = ""
                                    erreur = "Cet accompagnement n'est plus ouvert."
                                } catch (e: Exception) {
                                    // Refus du serveur (ex. 422 « sans nommer de trouble ») : texte conservé pour correction.
                                    erreur = e.message
                                } finally {
                                    envoi = false
                                    confirmer = false
                                }
                            }
                        },
                    ) { Text("Enregistrer") }
                },
                dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Annuler") } },
            )
        }
        HorizontalDivider(Modifier.padding(vertical = 8.dp))
        Titre("Mes notes")
        Chargeur(version, modele::sessionPerdue, { direct(ouvertSinon<List<NoteAccompagnement>>(emptyList()) { client.notesAccompagnement(a.accompagnementId) }) }) { notes, _ ->
            if (notes.isEmpty()) Text("Aucune note.")
            notes.forEach { n ->
                Ligne(n.texte, "Le ${dateFr(n.creeLe)}")
                HorizontalDivider()
            }
        }
        OutlinedButton(onClick = fermer, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour") }
    }
}

// ---------- Élève et famille : mes aménagements ----------

@Composable
fun EcranMesAmenagements(modele: AppModele, c: EtatConnexion.Connecte) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes aménagements")
        when (c.espace.profil) {
            Profil.ELEVE -> c.me.eleveId?.let { ListeAmenagements(modele, it, famille = false) } ?: Text("Compte élève non lié.")
            Profil.FAMILLE -> AvecEnfants(modele) { e ->
                ListeAmenagements(modele, e.id, famille = true)
                PersonneDeConfiance(modele, e.id)
            }
            else -> Text(INDISPONIBLE)
        }
    }
}

@Composable
private fun ListeAmenagements(modele: AppModele, eleveId: String, famille: Boolean) {
    val client = modele.client!!
    Chargeur(eleveId, modele::sessionPerdue, { direct(ouvertSinon<List<MaMesure>>(emptyList()) { client.mesMesures(eleveId) }) }) { liste, recharger ->
        if (liste.isEmpty()) Text("Aucun aménagement à afficher.")
        liste.forEach { m ->
            Ligne(m.libelle, m.explication.ifBlank { null })
            // L'avis de l'élève n'est jamais rendu à sa famille (confidentialité de l'élève).
            if (!famille && !m.avis.isNullOrBlank()) Text("Mon avis : ${Inclusion.libelleAvis(m.avis!!)}", style = MaterialTheme.typography.bodyMedium)
            // Seul l'élève donne son avis (INC-283) ; le serveur refuse tout autre appelant.
            if (!famille) AvisEleve(modele, eleveId, m, recharger)
            HorizontalDivider()
        }
    }
}

/** « Cette mesure m'aide / me gêne / je ne sais pas » : trois touches, le dernier avis fait foi côté serveur. */
@Composable
private fun AvisEleve(modele: AppModele, eleveId: String, m: MaMesure, recharger: () -> Unit) {
    var envoi by remember(m.code) { mutableStateOf(false) }
    var message by remember(m.code) { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Text("Cette mesure, pour moi :", style = MaterialTheme.typography.bodySmall)
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Inclusion.AVIS.forEach { avis ->
            OutlinedButton(
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("avis-${m.code}-$avis"),
                onClick = {
                    envoi = true
                    message = null
                    portee.launch {
                        try {
                            modele.client!!.donnerRetour(DonnerRetourBody(eleveId, m.code, avis))
                            recharger()
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            message = e.message ?: "Ton avis n'est pas parti. Réessaie."
                        }
                        envoi = false
                    }
                },
            ) { Text(Inclusion.libelleAvis(avis)) }
        }
    }
    message?.let { Text(it, color = MaterialTheme.colorScheme.error) }
}

// ---------- Professeur : aménagements d'un élève de la fiche d'appel ----------

/**
 * Bouton « Aménagements » d'une ligne d'appel. L'ouverture vaut accusé de lecture (INC-164) : une confirmation évite
 * l'accusé par une touche accidentelle. Le serveur décide ; 403 et liste vide se lisent sans révéler d'existence.
 */
@Composable
fun BoutonAmenagements(modele: AppModele, eleveId: String, nom: String, libelle: String = "Aménagements", apres: () -> Unit = {}) {
    var etape by remember { mutableIntStateOf(0) } // 0 fermé, 1 confirmation, 2 résultat
    var mesures by remember { mutableStateOf<List<String>?>(null) }
    var chargement by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    TextButton(onClick = { etape = 1 }, modifier = Modifier.heightIn(min = 48.dp).testTag("amenagements-$eleveId")) { Text(libelle) }
    if (etape == 1) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!chargement) etape = 0 },
            title = { Text("Ouvrir les aménagements ?") },
            text = { Text("L'ouverture est enregistrée : vous attestez avoir pris connaissance des aménagements de $nom.") },
            confirmButton = {
                TextButton(
                    enabled = !chargement,
                    onClick = {
                        chargement = true
                        portee.launch {
                            mesures = try {
                                modele.client!!.lireMesures(eleveId).map { it.libelle }
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue(); null
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: ErreurApi.Introuvable) {
                                emptyList() // aucun aménagement en vigueur : cas normal
                            } catch (e: Exception) {
                                null // 403 ou erreur : « information non disponible »
                            }
                            chargement = false
                            etape = 2
                            if (mesures != null) apres() // accusé de lecture fait : la liste appelante se met à jour
                        }
                    },
                ) { Text("Ouvrir") }
            },
            dismissButton = { TextButton(enabled = !chargement, onClick = { etape = 0 }) { Text("Annuler") } },
        )
    }
    if (etape == 2) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { etape = 0; mesures = null },
            title = { Text("Aménagements de $nom") },
            text = {
                val l = mesures
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    when {
                        l == null -> Text(INDISPONIBLE)
                        l.isEmpty() -> Text("Aucun aménagement en vigueur.")
                        else -> l.forEach { Text("• $it") }
                    }
                }
            },
            confirmButton = { TextButton(onClick = { etape = 0; mesures = null }) { Text("Fermer") } },
        )
    }
}
