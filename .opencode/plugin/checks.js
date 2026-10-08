// Vérification rapide après chaque écriture d'un fichier .rs, .ts ou .svelte :
// `npm run check:quick` (cargo check + tsc), sortie collée dans le résultat de l'outil
// pour que l'agent voie le rouge sans qu'on le lui demande. Le hook git pre-commit, lui,
// bloque le commit si `npm run check` n'est pas vert.
export const ChecksPlugin = async ({ $, directory }) => {
  return {
    "tool.execute.after": async (input, output) => {
      if (input.tool !== "edit" && input.tool !== "write") return
      const file = input.args?.filePath ?? input.args?.path ?? ""
      if (!/\.(rs|ts|svelte)$/.test(file)) return

      const res = await $`npm run -s check:quick`.cwd(directory).quiet().nothrow()
      output.output +=
        "\n\n--- check:quick après écriture ---\n" + res.stdout.toString() + res.stderr.toString()
    },
  }
}
