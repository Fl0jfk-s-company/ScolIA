package fr.scolia.mobile.core

import kotlinx.serialization.Serializable

// ---------- Changer d'espace : un professeur qui est aussi parent (personnels, socle 6, lots P2 et P12 ; PRS-29) ----------
// Sources : `ent-types/src/personnels.rs` (`CasquettesDto`), `GET /auth/casquettes`, `POST /auth/casquette`. Le serveur garde la
// casquette dans la session : après la bascule, l'appli relit qui elle est et ses droits, sans nouvelle connexion.

@Serializable
data class Casquette(val code: String, val libelle: String, val active: Boolean = false)

@Serializable
data class CasquettesSession(val casquettes: List<Casquette> = emptyList())

@Serializable
internal data class BasculerCasquetteCorps(val casquette: String)

/** Miroir : `Casquettes.swift`. */
object Casquettes {
    /** Espaces vers lesquels basculer ; vide si le compte n'a qu'un espace (rien à montrer). */
    fun autres(s: CasquettesSession): List<Casquette> = if (s.casquettes.size < 2) emptyList() else s.casquettes.filter { !it.active }

    fun action(c: Casquette): String = "Passer dans : ${c.libelle}"
}

suspend fun ApiClient.casquettes(): CasquettesSession = get("/auth/casquettes", CasquettesSession.serializer())

suspend fun ApiClient.basculerCasquette(code: String): CasquettesSession =
    post("/auth/casquette", json.encodeToString(BasculerCasquetteCorps.serializer(), BasculerCasquetteCorps(code)), CasquettesSession.serializer())
