package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.LslLivret
import fr.scolia.mobile.core.LslLivretAppreciation
import fr.scolia.mobile.core.LslLivretCours
import fr.scolia.mobile.core.LslLivretMoi
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.lslDemanderExplication
import fr.scolia.mobile.core.lslEnregistrerAppreciation
import fr.scolia.mobile.core.lslMesCours
import fr.scolia.mobile.core.lslMoi
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

// Livret scolaire du lycée (socle 23, B11). Professeur : rédiger l'appréciation annuelle de ses cours (brouillon ou validée). Élève et
// famille : lire le livret, demander une explication sur l'avis une fois visé. Données d'élèves : lecture à chaque ouverture auprès du
// serveur (jamais le cache hors ligne), aucun rafraîchissement automatique. Le serveur juge tout : un refus ou un « introuvable » masque
// la section sans en dire plus ; un livret visé refuse les modifications et le serveur le dit. Écritures avec clé d'intention et
// confirmation avant l'envoi. Tableur, engagements, visa et réponse aux explications : web.

val ecranLslLivret = EcranDeclare(LslLivret.MODULE) { m, c, _ -> EcranLslLivret(m, c) }

private fun <T> lslDirect(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Lecture dont un refus ou un « introuvable » donne `null` : la section n'est alors pas affichée. */
private suspend fun <T : Any> lslOuNull(lire: suspend () -> T): T? = try {
    lire()
} catch (e: ErreurApi.Interdit) {
    null
} catch (e: ErreurApi.Introuvable) {
    null
}

/** État d'un geste d'écriture : envoi en cours, erreur et message de réussite. */
private class LslLivretGestes(private val modele: AppModele, private val portee: CoroutineScope) {
    var envoi by mutableStateOf(false)
    var erreur by mutableStateOf<String?>(null)
    var message by mutableStateOf<String?>(null)

    fun agir(ok: String, apres: () -> Unit = {}, action: suspend () -> Unit) {
        envoi = true
        portee.launch {
            erreur = null
            try {
                action()
                message = ok
                apres()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: ErreurApi.HorsLigne) {
                erreur = LslLivret.MESSAGE_COUPURE
            } catch (e: ErreurApi.Interdit) {
                erreur = "Cette action n'est pas disponible pour vous."
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message ?: "L'opération n'a pas abouti."
            } finally {
                envoi = false
            }
        }
    }
}

@Composable
private fun rememberLslGestes(modele: AppModele): LslLivretGestes {
    val portee = rememberCoroutineScope()
    return remember(modele) { LslLivretGestes(modele, portee) }
}

@Composable
private fun LslRubrique(texte: String) {
    Text(texte, Modifier.semantics { heading() }.padding(top = 8.dp), style = MaterialTheme.typography.titleMedium)
}

@Composable
private fun LslBouton(texte: String, desc: String? = null, actif: Boolean = true, onClick: () -> Unit) {
    OutlinedButton(
        onClick = onClick,
        enabled = actif,
        modifier = Modifier.heightIn(min = 48.dp).let { if (desc != null) it.semantics { contentDescription = desc } else it },
    ) { Text(texte) }
}

/** Fenêtre de confirmation ou de saisie : rien ne part avant le bouton principal. */
@Composable
private fun LslDialogue(titre: String, g: LslLivretGestes, ok: String, surOk: () -> Unit, fermer: () -> Unit, contenu: @Composable () -> Unit) {
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!g.envoi) fermer() },
        title = { Text(titre) },
        text = { Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) { contenu(); MessageErreur(g.erreur) } },
        confirmButton = { TextButton(enabled = !g.envoi, onClick = surOk, modifier = Modifier.heightIn(min = 48.dp)) { Text(ok) } },
        dismissButton = { TextButton(enabled = !g.envoi, onClick = fermer, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour") } },
    )
}

@Composable
fun EcranLslLivret(modele: AppModele, c: EtatConnexion.Connecte) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Livret scolaire du lycée")
        when (c.espace.profil) {
            Profil.PERSONNEL -> LslProfesseur(modele)
            else -> LslFamille(modele)
        }
    }
}

// ---------- Professeur : appréciations annuelles de mes cours ----------

@Composable
private fun LslProfesseur(modele: AppModele) {
    val g = rememberLslGestes(modele)
    var aRediger by remember { mutableStateOf<Pair<LslLivretCours, LslLivretAppreciation>?>(null) }
    Chargeur("lsl-mes-cours", modele::sessionPerdue, { lslDirect(lslOuNull { modele.client!!.lslMesCours() }) }) { cours, recharger ->
        g.message?.let { Text(it, Modifier.testTag("lsl-message")) }
        if (cours == null) {
            Text(LslLivret.INDISPONIBLE)
        } else if (cours.isEmpty()) {
            Text("Aucun cours à renseigner : le livret ne concerne que les élèves de première et de terminale.")
        }
        cours?.forEach { co ->
            LslRubrique(co.libelle)
            val restantes = LslLivret.restantes(co)
            Text(
                if (restantes == 0) "Toutes les appréciations sont validées." else "$restantes appréciation(s) à valider.",
                style = MaterialTheme.typography.bodySmall,
            )
            co.eleves.forEach { e ->
                Ligne(LslLivret.nomComplet(e.prenom, e.nom), LslLivret.resume(e))
                LslBouton(
                    if (e.texte == null) "Rédiger" else "Modifier",
                    desc = "Rédiger l'appréciation de ${e.prenom} ${e.nom} pour ${co.libelle}",
                ) { g.erreur = null; g.message = null; aRediger = co to e }
                HorizontalDivider()
            }
        }
        aRediger?.let { (co, e) ->
            LslDialogueAppreciation(g, modele, co, e, fermer = { aRediger = null }, apres = { aRediger = null; recharger() })
        }
    }
}

@Composable
private fun LslDialogueAppreciation(
    g: LslLivretGestes,
    modele: AppModele,
    cours: LslLivretCours,
    e: LslLivretAppreciation,
    fermer: () -> Unit,
    apres: () -> Unit,
) {
    var texte by remember(e) { mutableStateOf(e.texte.orEmpty()) }
    var valider by remember(e) { mutableStateOf<Boolean?>(null) }
    val choix = valider
    if (choix == null) {
        LslDialogue(
            "Appréciation de ${LslLivret.nomComplet(e.prenom, e.nom)}", g, "Enregistrer le brouillon",
            surOk = {
                val err = LslLivret.erreurAppreciation(texte)
                g.erreur = err
                if (err == null) valider = false
            },
            fermer = fermer,
        ) {
            Text(cours.libelle, style = MaterialTheme.typography.titleSmall)
            OutlinedTextField(
                texte, { texte = it; g.erreur = null },
                label = { Text("Appréciation annuelle") },
                supportingText = { Text("${LslLivret.longueur(texte)} / ${LslLivret.TEXTE_MAX} caractères") },
                minLines = 4,
                modifier = Modifier.fillMaxWidth(),
            )
            LslBouton("Valider l'appréciation", desc = "Valider l'appréciation de ${e.prenom} ${e.nom}", actif = !g.envoi) {
                val err = LslLivret.erreurAppreciation(texte)
                g.erreur = err
                if (err == null) valider = true
            }
        }
    } else {
        LslDialogue(
            if (choix) "Valider cette appréciation ?" else "Enregistrer ce brouillon ?", g,
            if (choix) "Valider" else "Enregistrer",
            surOk = {
                val corps = LslLivret.corpsAppreciation(cours.coursId, e, texte, choix)
                g.agir(if (choix) LslLivret.APPRECIATION_VALIDEE else LslLivret.APPRECIATION_ENREGISTREE, apres = apres) {
                    modele.cles.executer(LslLivret.intentionAppreciation(corps)) { k -> modele.client!!.lslEnregistrerAppreciation(corps, k) }
                }
            },
            fermer = { valider = null },
        ) {
            Text("${LslLivret.nomComplet(e.prenom, e.nom)} — ${cours.libelle}", style = MaterialTheme.typography.titleSmall)
            Text(texte.trim())
            Text(
                if (choix) "L'appréciation est enregistrée comme validée. Elle reste modifiable tant que le chef d'établissement n'a pas visé le livret de l'élève."
                else "Le brouillon est enregistré ; il compte comme « à valider » dans le livret.",
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
}

// ---------- Élève et famille : mon livret ----------

@Composable
private fun LslFamille(modele: AppModele) {
    val g = rememberLslGestes(modele)
    var aDemander by remember { mutableStateOf<LslLivretMoi?>(null) }
    Chargeur("lsl-moi", modele::sessionPerdue, { lslDirect(lslOuNull { modele.client!!.lslMoi() }) }) { livrets, recharger ->
        g.message?.let { Text(it, Modifier.testTag("lsl-message")) }
        if (livrets == null) {
            Text(LslLivret.INDISPONIBLE)
        } else if (livrets.isEmpty()) {
            Text(LslLivret.AUCUN_LIVRET)
        }
        livrets?.forEach { m ->
            LslRubrique(LslLivret.nomComplet(m.prenom, m.nom))
            val avis = m.avis
            if (avis == null) {
                Text("L'avis pour l'examen n'est pas encore communiqué : il le sera une fois visé par le chef d'établissement.")
            } else {
                Ligne("Avis pour l'examen", LslLivret.libelleAvis(avis), droite = m.viseLe?.let { "Visé le ${dateFr(it)}" })
            }
            Text("Engagements et responsabilités", style = MaterialTheme.typography.titleSmall)
            if (m.engagements.isEmpty()) Text("Aucun engagement renseigné.")
            m.engagements.forEach { Text("• $it") }
            if (avis != null) {
                Text("Mes demandes d'explication", style = MaterialTheme.typography.titleSmall)
                if (m.demandes.isEmpty()) Text("Aucune demande.")
                m.demandes.forEach { d ->
                    Ligne(d.message, "Demandée le ${dateFr(d.demandeeLe)}", droite = LslLivret.libelleDemande(d))
                    d.reponse?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
                }
                if (LslLivret.peutDemander(m)) {
                    LslBouton("Demander une explication", desc = "Demander une explication sur l'avis de ${m.prenom} ${m.nom}") {
                        g.erreur = null; g.message = null; aDemander = m
                    }
                }
            }
            HorizontalDivider()
        }
        aDemander?.let { m ->
            LslDialogueDemande(g, modele, m, fermer = { aDemander = null }, apres = { aDemander = null; recharger() })
        }
    }
}

@Composable
private fun LslDialogueDemande(g: LslLivretGestes, modele: AppModele, m: LslLivretMoi, fermer: () -> Unit, apres: () -> Unit) {
    var texte by remember(m) { mutableStateOf("") }
    LslDialogue(
        "Demander une explication", g, "Envoyer la demande",
        surOk = {
            val err = LslLivret.erreurMessage(texte)
            g.erreur = err
            if (err == null) {
                val corps = LslLivret.corpsMessage(texte)
                g.agir(LslLivret.DEMANDE_ENVOYEE, apres = apres) {
                    modele.cles.executer(LslLivret.intentionDemande(m.eleveId, corps)) { k -> modele.client!!.lslDemanderExplication(m.eleveId, corps, k) }
                }
            }
        },
        fermer = fermer,
    ) {
        Text("Avis de ${LslLivret.nomComplet(m.prenom, m.nom)}", style = MaterialTheme.typography.titleSmall)
        Text("Votre question est transmise à l'établissement, qui vous répondra ici. Une seule demande à la fois.", style = MaterialTheme.typography.bodySmall)
        OutlinedTextField(
            texte, { texte = it; g.erreur = null },
            label = { Text("Votre question") },
            supportingText = { Text("${LslLivret.longueur(texte)} / ${LslLivret.MESSAGE_MAX} caractères") },
            minLines = 3,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}
